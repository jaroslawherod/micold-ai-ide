//! The coordinator record (#2451): a named coordinator and the projects it may use. The selection
//! is the permission (M12b enforces it); the registry check is the caller's, the input limits are
//! the store's (FR-010).

use std::collections::BTreeSet;
use std::fmt;

use serde::{Deserialize, Serialize};

use super::unit::{CoordinatorId, IMPLICIT_COORDINATOR};
use crate::fleet::store::StoreError;
use crate::platform::client_api::messages::CoordinatorRow;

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
}

impl From<CoordinatorRecord> for CoordinatorRow {
    fn from(record: CoordinatorRecord) -> Self {
        Self {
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
        })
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

/// Why a coordinator store call failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CoordinatorError {
    /// The input breaks a rule; the text is the refusal reason (`invalid_name`, `invalid_project`,
    /// `too_many_projects`).
    Invalid(&'static str),
    /// The name is `implicit`, or a set names the `implicit` coordinator.
    ReservedName,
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
        };
        let json = serde_json::to_string(&record).unwrap();
        assert!(json.contains(r#""created_at":1700000000"#), "{json}");
        let back: CoordinatorRecord = serde_json::from_str(&json).unwrap();
        assert_eq!(back, record);
    }
}
