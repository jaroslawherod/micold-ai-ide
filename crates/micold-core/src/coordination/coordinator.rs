//! The coordinator record (#2451): a named coordinator and the projects it may use. The selection
//! is the permission (M12b enforces it); the registry check is the caller's, the input limits are
//! the store's (FR-010).

use std::collections::BTreeSet;
use std::fmt;

use serde::{Deserialize, Serialize};

use super::unit::{CoordinatorId, IMPLICIT_COORDINATOR};
use crate::fleet::store::StoreError;
use crate::platform::client_api::messages::{
    CoordinatorChoicesWire, CoordinatorRow, DefaultModelsWire,
};
use crate::sessions::structured::effort::{EffortChoice, EffortLevel, EFFORT_LEVELS};
use crate::sessions::structured::model::{ModelChoice, ModelName, MODEL_SHORTCUTS};

/// The longest coordinator name, in bytes.
pub const MAX_NAME_BYTES: usize = 128;

/// The most projects one selection holds.
pub const MAX_PROJECTS: usize = 256;

/// A coordinator as the store keeps it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CoordinatorRecord {
    /// The coordinator's id: a UUID, or `implicit` for M5's record.
    pub id: CoordinatorId,
    /// The name, unique per tenant.
    pub name: String,
    /// The creating actor (`client:<role>`); none for the `implicit` record.
    pub creator: Option<String>,
    /// Creation time, unix seconds.
    pub created_at: i64,
    /// The projects it may use: a sorted set.
    pub projects: Vec<String>,
    /// What its own session and its workers start on (#2811).
    #[serde(default)]
    pub choices: CoordinatorChoices,
    /// Whether its workers fix failed checks and conflicts without being asked (#3072).
    pub auto_fix: bool,
}

/// The model and effort one session starts on (#2811); a `Default` value adds nothing to the start.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionPicks {
    /// The model.
    pub model: ModelChoice,
    /// The effort.
    pub effort: EffortChoice,
}

impl SessionPicks {
    /// The picks two stored values name. One that is no name any more reads as `Default`: a stored
    /// choice never fails a start (FR-003a).
    pub fn stored(model: Option<String>, effort: Option<String>) -> Self {
        let model = model.and_then(|name| ModelName::parse(&name).ok());
        let effort = effort.and_then(|name| EffortLevel::parse(&name).ok());
        Self {
            model: model.map_or(ModelChoice::Default, ModelChoice::Named),
            effort: effort.map_or(EffortChoice::Default, EffortChoice::Level),
        }
    }

    /// The model and the effort as a store and the wire keep them: `None` for `Default`.
    pub fn to_stored(&self) -> (Option<String>, Option<String>) {
        let model = match &self.model {
            ModelChoice::Default => None,
            ModelChoice::Named(name) => Some(name.as_str().to_owned()),
        };
        let effort = match &self.effort {
            EffortChoice::Default => None,
            EffortChoice::Level(level) => Some(level.as_str().to_owned()),
        };
        (model, effort)
    }

    /// Whether both values are `Default`.
    pub fn is_default(&self) -> bool {
        self.model.is_default() && self.effort.is_default()
    }

    /// These picks with `default`, the matching model of Settings, for a model that is still at
    /// `Default` (#2992 FR-004, FR-005). The effort is never touched (FR-006).
    pub fn or_model(self, default: &ModelChoice) -> Self {
        if self.model.is_default() {
            Self {
                model: default.clone(),
                ..self
            }
        } else {
            self
        }
    }
}

/// The models Settings holds for the coordinators and for the workers whose start is given no
/// closer one (#2992 FR-001).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DefaultModels {
    /// The coordinators' own sessions'.
    pub coordinator: ModelChoice,
    /// The sessions' that a coordinator starts.
    pub worker: ModelChoice,
}

impl DefaultModels {
    /// The pair two stored values name; as [`SessionPicks::stored`], one that is no name reads as
    /// `Default`.
    pub fn stored(coordinator: Option<String>, worker: Option<String>) -> Self {
        let model = |name| SessionPicks::stored(name, None).model;
        Self {
            coordinator: model(coordinator),
            worker: model(worker),
        }
    }
}

impl From<&DefaultModels> for DefaultModelsWire {
    fn from(defaults: &DefaultModels) -> Self {
        let name = |model: &ModelChoice| match model {
            ModelChoice::Default => None,
            ModelChoice::Named(name) => Some(name.as_str().to_owned()),
        };
        Self {
            coordinator: name(&defaults.coordinator),
            worker: name(&defaults.worker),
        }
    }
}

/// What a coordinator's own session and, separately, its workers start on (#2811 FR-001).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CoordinatorChoices {
    /// Its own session's.
    pub own: SessionPicks,
    /// The default of the workers it starts.
    pub workers: SessionPicks,
}

impl CoordinatorChoices {
    /// The choices `wire` names. Only a value the session pickers offer is one (FR-006); any other
    /// is refused [`CoordinatorError::InvalidChoice`] with its field.
    pub fn parse(wire: &CoordinatorChoicesWire) -> Result<Self, CoordinatorError> {
        fn listed(
            value: &Option<String>,
            list: &[&str],
            field: &'static str,
        ) -> Result<Option<String>, CoordinatorError> {
            match value {
                Some(named) if !list.contains(&named.as_str()) => {
                    Err(CoordinatorError::InvalidChoice(field))
                }
                _ => Ok(value.clone()),
            }
        }
        Ok(Self {
            own: SessionPicks::stored(
                listed(&wire.model, &MODEL_SHORTCUTS, "model")?,
                listed(&wire.effort, &EFFORT_LEVELS, "effort")?,
            ),
            workers: SessionPicks::stored(
                listed(&wire.worker_model, &MODEL_SHORTCUTS, "worker_model")?,
                listed(&wire.worker_effort, &EFFORT_LEVELS, "worker_effort")?,
            ),
        })
    }
}

impl From<&CoordinatorChoices> for CoordinatorChoicesWire {
    fn from(choices: &CoordinatorChoices) -> Self {
        let (model, effort) = choices.own.to_stored();
        let (worker_model, worker_effort) = choices.workers.to_stored();
        Self {
            model,
            effort,
            worker_model,
            worker_effort,
        }
    }
}

/// The values a worker's start names: `None` for one it does not name, which is not the same as
/// naming `default`, the CLI's own (#2811 FR-004).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NamedPicks {
    /// The named model.
    pub model: Option<ModelChoice>,
    /// The named effort.
    pub effort: Option<EffortChoice>,
}

/// How a worker's session starts, resolved once when its start is handled (#2811 FR-004).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkerSession {
    /// Whether the start asked for a session that is not structured, which takes no picks.
    pub terminal: bool,
    /// What it starts on.
    pub picks: SessionPicks,
    /// Which of these are the project's confirmed values (#2996 FR-020).
    #[serde(default)]
    pub of_project: OfProject,
}

/// Which picks of a worker's session are the confirmed values of its project (#2996 FR-020).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct OfProject {
    /// The model.
    pub model: bool,
    /// The effort.
    pub effort: bool,
}

impl WorkerSession {
    /// Per value the `named` one, else that of `workers`. A start that names `structured: false`
    /// is a terminal session's, without any (FR-004a).
    pub fn resolve(named: NamedPicks, structured: Option<bool>, workers: &SessionPicks) -> Self {
        if structured == Some(false) {
            return Self {
                terminal: true,
                ..Self::default()
            };
        }
        Self {
            terminal: false,
            of_project: OfProject::default(),
            picks: SessionPicks {
                model: named.model.unwrap_or_else(|| workers.model.clone()),
                effort: named.effort.unwrap_or_else(|| workers.effort.clone()),
            },
        }
    }
}

impl From<CoordinatorRecord> for CoordinatorRow {
    fn from(record: CoordinatorRecord) -> Self {
        Self {
            choices: (&record.choices).into(),
            auto_fix: record.auto_fix,
            // Needs the values of the projects, which a record does not have (#3247).
            settings: None,
            id: record.id.to_string(),
            name: record.name,
            projects: record.projects,
        }
    }
}

/// Now in unix seconds, as the store's `created_at` keeps it.
pub fn unix_now() -> i64 {
    i64::try_from(crate::fleet::startup_result::now_secs()).unwrap_or(i64::MAX)
}

/// What a new coordinator needs: a valid name and a valid selection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewCoordinator {
    name: String,
    projects: Vec<String>,
    choices: CoordinatorChoices,
}

impl NewCoordinator {
    /// A new coordinator; a blank, over-long or reserved name and an invalid selection are refused.
    pub fn new(name: impl Into<String>, projects: Vec<String>) -> Result<Self, CoordinatorError> {
        let name = name.into().trim().to_owned();
        if name.is_empty() || name.len() > MAX_NAME_BYTES {
            return Err(CoordinatorError::Invalid("invalid_name"));
        }
        if name == IMPLICIT_COORDINATOR {
            return Err(CoordinatorError::ReservedName);
        }
        Ok(Self {
            name,
            projects: validate_projects(projects)?,
            choices: CoordinatorChoices::default(),
        })
    }

    /// The same coordinator with `choices` (#2811); without them all four are `Default`.
    #[must_use]
    pub fn with_choices(self, choices: CoordinatorChoices) -> Self {
        Self { choices, ..self }
    }

    /// What its sessions start on.
    pub fn choices(&self) -> &CoordinatorChoices {
        &self.choices
    }

    /// The name, trimmed.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The selection: sorted, each id once.
    pub fn projects(&self) -> &[String] {
        &self.projects
    }
}

/// The selection `projects` names as a sorted set: each id non-empty, at most [`MAX_PROJECTS`]
/// once duplicates are dropped.
pub fn validate_projects(projects: Vec<String>) -> Result<Vec<String>, CoordinatorError> {
    if projects.iter().any(|p| p.trim().is_empty()) {
        return Err(CoordinatorError::Invalid("invalid_project"));
    }
    let set: BTreeSet<String> = projects.into_iter().collect();
    if set.len() > MAX_PROJECTS {
        return Err(CoordinatorError::Invalid("too_many_projects"));
    }
    Ok(set.into_iter().collect())
}

/// The selection `projects` that replaces coordinator `id`'s: [`validate_projects`], and the
/// `implicit` coordinator is refused [`CoordinatorError::ReservedName`] since it keeps an empty
/// selection (FR-008).
pub fn validate_set(
    id: &CoordinatorId,
    projects: Vec<String>,
) -> Result<Vec<String>, CoordinatorError> {
    if id.as_str() == IMPLICIT_COORDINATOR {
        return Err(CoordinatorError::ReservedName);
    }
    validate_projects(projects)
}

/// A selection replaced: the list before and after.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectChange {
    /// The coordinator's name, read in the same write.
    pub name: String,
    /// The selection before.
    pub before: Vec<String>,
    /// The selection after.
    pub after: Vec<String>,
}

impl ProjectChange {
    /// Whether the two lists differ as sets.
    pub fn changed(&self) -> bool {
        self.before.iter().collect::<BTreeSet<_>>() != self.after.iter().collect::<BTreeSet<_>>()
    }

    /// The ids in `after` and not in `before`, sorted.
    pub fn added(&self) -> Vec<String> {
        Self::missing(&self.after, &self.before)
    }

    /// The ids in `before` and not in `after`, sorted.
    pub fn removed(&self) -> Vec<String> {
        Self::missing(&self.before, &self.after)
    }

    fn missing(from: &[String], other: &[String]) -> Vec<String> {
        let other: BTreeSet<&String> = other.iter().collect();
        let mut ids: Vec<String> = from
            .iter()
            .filter(|p| !other.contains(p))
            .cloned()
            .collect();
        ids.sort();
        ids.dedup();
        ids
    }
}

/// A coordinator's choices replaced (#2811 FR-010): the values before and after.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChoicesChange {
    /// The coordinator's name, read in the same write.
    pub name: String,
    /// The choices before.
    pub before: CoordinatorChoices,
    /// The choices after.
    pub after: CoordinatorChoices,
}

impl ChoicesChange {
    /// Whether any of the four values differs.
    pub fn changed(&self) -> bool {
        self.before != self.after
    }
}

/// Why a coordinator store call failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CoordinatorError {
    /// The input breaks a rule; the text is the refusal reason (`invalid_name`, `invalid_project`,
    /// `too_many_projects`).
    Invalid(&'static str),
    /// The name is `implicit`, or a set names the `implicit` coordinator.
    ReservedName,
    /// A model or effort outside the offered lists (#2811 FR-006); the text is its field.
    InvalidChoice(&'static str),
    /// The tenant has a coordinator of this name.
    DuplicateName,
    /// No such coordinator.
    NotFound,
    /// The store failed.
    Store(StoreError),
}

impl fmt::Display for CoordinatorError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Invalid(why) => write!(f, "invalid coordinator: {why}"),
            Self::ReservedName => f.write_str("the coordinator name is reserved"),
            Self::InvalidChoice(field) => write!(f, "{field} is not one of the offered values"),
            Self::DuplicateName => f.write_str("a coordinator of this name exists"),
            Self::NotFound => f.write_str("no such coordinator"),
            Self::Store(error) => write!(f, "{error}"),
        }
    }
}

impl std::error::Error for CoordinatorError {}

impl From<StoreError> for CoordinatorError {
    fn from(error: StoreError) -> Self {
        Self::Store(error)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(n: usize) -> Vec<String> {
        (0..n).map(|i| format!("p{i:04}")).collect()
    }

    #[test]
    fn a_blank_name_is_refused() {
        for name in ["", "   ", "\t\n"] {
            assert_eq!(
                NewCoordinator::new(name, vec![]),
                Err(CoordinatorError::Invalid("invalid_name")),
                "{name:?}"
            );
        }
    }

    #[test]
    fn a_name_of_128_bytes_is_allowed_and_129_is_not() {
        assert!(NewCoordinator::new("a".repeat(128), vec![]).is_ok());
        assert_eq!(
            NewCoordinator::new("a".repeat(129), vec![]),
            Err(CoordinatorError::Invalid("invalid_name"))
        );
        // Bytes, not characters: 65 two-byte characters are 130 bytes.
        assert_eq!(
            NewCoordinator::new("é".repeat(65), vec![]),
            Err(CoordinatorError::Invalid("invalid_name"))
        );
    }

    #[test]
    fn implicit_is_reserved_but_implicit_in_another_case_is_allowed() {
        assert_eq!(
            NewCoordinator::new("implicit", vec![]),
            Err(CoordinatorError::ReservedName)
        );
        assert!(NewCoordinator::new("Implicit", vec![]).is_ok());
    }

    #[test]
    fn the_name_is_kept_trimmed() {
        assert_eq!(NewCoordinator::new("  api ", vec![]).unwrap().name(), "api");
    }

    #[test]
    fn a_selection_of_256_is_allowed_and_257_is_not() {
        assert_eq!(
            NewCoordinator::new("api", ids(256))
                .unwrap()
                .projects()
                .len(),
            256
        );
        assert_eq!(
            NewCoordinator::new("api", ids(257)),
            Err(CoordinatorError::Invalid("too_many_projects"))
        );
        assert_eq!(
            validate_projects(ids(257)),
            Err(CoordinatorError::Invalid("too_many_projects"))
        );
        assert_eq!(validate_projects(ids(256)).unwrap().len(), 256);
    }

    #[test]
    fn duplicates_count_once_and_the_selection_is_sorted() {
        let new = NewCoordinator::new("api", vec!["b".into(), "a".into(), "b".into()]).unwrap();
        assert_eq!(new.projects(), ["a", "b"]);
    }

    #[test]
    fn an_empty_project_id_is_refused_and_an_empty_list_is_not() {
        assert_eq!(
            NewCoordinator::new("api", vec!["a".into(), String::new()]),
            Err(CoordinatorError::Invalid("invalid_project"))
        );
        assert_eq!(
            validate_projects(vec![" ".into()]),
            Err(CoordinatorError::Invalid("invalid_project"))
        );
        assert_eq!(validate_projects(vec![]), Ok(vec![]));
    }

    #[test]
    fn a_change_compares_as_sets() {
        let change = |before: &[&str], after: &[&str]| ProjectChange {
            name: String::new(),
            before: before.iter().map(|s| (*s).to_owned()).collect(),
            after: after.iter().map(|s| (*s).to_owned()).collect(),
        };
        assert!(!change(&["a", "b"], &["b", "a"]).changed());
        assert!(!change(&[], &[]).changed());
        let grown = change(&["a"], &["a", "b"]);
        assert!(grown.changed());
        assert_eq!(
            (grown.added(), grown.removed()),
            (vec!["b".to_owned()], vec![])
        );
        let swapped = change(&["a"], &["b"]);
        assert_eq!(
            (swapped.added(), swapped.removed()),
            (vec!["b".to_owned()], vec!["a".to_owned()])
        );
    }

    #[test]
    fn a_record_round_trips_through_json_with_its_creation_time() {
        let record = CoordinatorRecord {
            id: CoordinatorId::new("c1"),
            name: "api".to_owned(),
            creator: Some("client:owner".to_owned()),
            created_at: 1_700_000_000,
            projects: vec!["a".to_owned(), "b".to_owned()],
            choices: CoordinatorChoices::default(),
            auto_fix: true,
        };
        let json = serde_json::to_string(&record).unwrap();
        assert!(json.contains(r#""created_at":1700000000"#), "{json}");
        let back: CoordinatorRecord = serde_json::from_str(&json).unwrap();
        assert_eq!(back, record);
    }

    fn picks(model: Option<&str>, effort: Option<&str>) -> SessionPicks {
        SessionPicks::stored(model.map(str::to_owned), effort.map(str::to_owned))
    }

    fn wire(values: [Option<&str>; 4]) -> CoordinatorChoicesWire {
        let [model, effort, worker_model, worker_effort] = values.map(|v| v.map(str::to_owned));
        CoordinatorChoicesWire {
            model,
            effort,
            worker_model,
            worker_effort,
        }
    }

    /// #2811 FR-006: a value outside the lists is refused with its field; absent is Default.
    #[test]
    fn choices_parse_only_the_listed_values_and_name_the_refused_field() {
        let named = [Some("opus"), Some("high"), Some("sonnet"), None];
        let parsed = CoordinatorChoices::parse(&wire(named)).unwrap();
        assert_eq!(parsed.own, picks(Some("opus"), Some("high")));
        assert_eq!(parsed.workers, picks(Some("sonnet"), None));
        assert_eq!(CoordinatorChoicesWire::from(&parsed), wire(named));
        assert_eq!(
            CoordinatorChoices::parse(&wire([None; 4])),
            Ok(CoordinatorChoices::default())
        );
        let fields = ["model", "effort", "worker_model", "worker_effort"];
        for (at, field) in fields.into_iter().enumerate() {
            for bad in ["", "gpt-4", "--x", "a b", "HIGH", "auto", "default"] {
                let mut values = [None; 4];
                values[at] = Some(bad);
                assert_eq!(
                    CoordinatorChoices::parse(&wire(values)),
                    Err(CoordinatorError::InvalidChoice(field)),
                    "{field}={bad}"
                );
            }
        }
    }

    /// #2811 FR-003a: a stored value that is no name any more reads as Default.
    #[test]
    fn a_stored_value_that_is_no_name_reads_as_default() {
        assert_eq!(picks(Some("a b"), Some("auto")), SessionPicks::default());
        assert_eq!(
            picks(Some("opus"), None).to_stored(),
            (Some("opus".to_owned()), None)
        );
    }

    /// #2811 FR-004, FR-004a: per value the named one, else the default; a terminal takes none.
    #[test]
    fn a_worker_takes_each_named_value_and_the_default_for_the_others() {
        let workers = picks(Some("sonnet"), Some("low"));
        let opus = picks(Some("opus"), None).model;
        let high = picks(None, Some("high")).effort;
        let table = [
            (None, None, picks(Some("sonnet"), Some("low"))),
            (Some(opus.clone()), None, picks(Some("opus"), Some("low"))),
            (None, Some(high), picks(Some("sonnet"), Some("high"))),
            (Some(ModelChoice::Default), None, picks(None, Some("low"))),
            (
                None,
                Some(EffortChoice::Default),
                picks(Some("sonnet"), None),
            ),
        ];
        for (model, effort, want) in table {
            let named = NamedPicks { model, effort };
            for structured in [None, Some(true)] {
                let got = WorkerSession::resolve(named.clone(), structured, &workers);
                assert_eq!((got.terminal, got.picks), (false, want.clone()));
            }
            let shell = WorkerSession::resolve(named, Some(false), &workers);
            assert_eq!(
                (shell.terminal, shell.picks),
                (true, SessionPicks::default())
            );
        }
        let one = NamedPicks {
            model: Some(opus),
            effort: None,
        };
        let without = WorkerSession::resolve(one, None, &SessionPicks::default());
        assert_eq!(without.picks, picks(Some("opus"), None));
    }

    /// #2992 FR-004, FR-005, FR-006 (SC-002): the shared vector, one row per level that can name the
    /// model; the client's mock is held to the same rows (`mockContract.test.ts`).
    #[test]
    fn default_models_resolve_every_row_of_the_shared_vector() {
        const ROWS: &str =
            include_str!("../../../../packages/protocol/tests/vectors/default-models.json");
        let rows: Vec<serde_json::Value> = serde_json::from_str(ROWS).unwrap();
        assert!(rows.len() >= 12);
        for row in rows {
            let text = |value: &serde_json::Value| value.as_str().map(str::to_owned);
            let defaults = DefaultModels::stored(
                text(&row["defaults"]["coordinator"]),
                text(&row["defaults"]["worker"]),
            );
            let wire: CoordinatorChoicesWire =
                serde_json::from_value(row["choices"].clone()).unwrap();
            let choices = CoordinatorChoices::parse(&wire).unwrap();
            let picks = if row["session"] == "coordinator" {
                choices.own.or_model(&defaults.coordinator)
            } else {
                let named = NamedPicks {
                    model: text(&row["named"])
                        .map(|name| picks(Some(name.as_str()).filter(|n| *n != "default"), None))
                        .map(|picks| picks.model),
                    effort: None,
                };
                let workers = choices.workers.or_model(&defaults.worker);
                WorkerSession::resolve(named, Some(true), &workers).picks
            };
            let want = (text(&row["model"]), text(&row["effort"]));
            assert_eq!(picks.to_stored(), want, "{}", row["name"]);
        }
    }

    /// #2992 FR-006, FR-009: only a model still at `Default` is filled in, the effort never is, and
    /// a start that takes no picks takes no default either.
    #[test]
    fn default_models_fill_only_a_default_model() {
        let opus = picks(Some("opus"), None).model;
        let filled = picks(None, None).or_model(&opus);
        assert_eq!(filled, picks(Some("opus"), None));
        let kept = picks(Some("haiku"), Some("low")).or_model(&opus);
        assert_eq!(kept, picks(Some("haiku"), Some("low")));
        let none = picks(None, Some("low")).or_model(&ModelChoice::Default);
        assert_eq!(none, picks(None, Some("low")));
        let terminal = WorkerSession::resolve(NamedPicks::default(), Some(false), &filled);
        assert!(terminal.terminal && terminal.picks.is_default());
    }

    /// #2992 data-model.md: a stored text that is no model name any more reads as `Default`; a name
    /// the pickers no longer offer is kept.
    #[test]
    fn default_models_read_a_stored_text_that_is_no_name_as_default() {
        let read = DefaultModels::stored(Some("a b".to_owned()), Some("gone-model".to_owned()));
        assert!(read.coordinator.is_default());
        assert_eq!(read.worker, picks(Some("gone-model"), None).model);
        assert_eq!(DefaultModels::stored(None, None), DefaultModels::default());
    }
}
