//! The watching of CI on the default branch of each repository that a running coordinator has
//! selected (#2905, specs/2905-main-ci-event).

use serde::{Deserialize, Serialize};

/// When requests about one repository were sent, Unix seconds (research R9): at most 300 an hour
/// (FR-013), also over a restart.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Budget {
    /// When the last cycle began.
    pub cycle: i64,
    /// When the default branch was last read.
    pub branch: i64,
    /// When one old run was last looked at.
    pub look: i64,
    /// The times of all other requests of the last 60 minutes.
    pub other: Vec<i64>,
}
