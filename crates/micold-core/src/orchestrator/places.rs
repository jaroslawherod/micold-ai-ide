//! Who gets one of a template's places (#2915, data-model.md *Places*, FR-012, FR-015, FR-016).
//! Pure: the orchestrator fills the [`Book`] under its place lock from the store and the cluster.
//! What could not be read is refused by the caller, never judged on a guess.

use std::collections::BTreeSet;

/// A record that wants an instance of the template: a worker pod, a coordinator's runtime or a
/// daemon that an owner added.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Claim {
    /// It names its instance, made or not.
    Named(String),
    /// It has none now: between two attempts, or just accepted.
    Unnamed,
}

/// A coordinator that needs a pod and has no instance.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Waiting {
    /// Its id.
    pub coordinator: String,
    /// Since when it waits, Unix seconds.
    pub since: i64,
}

/// The places of one template now.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Book {
    /// The template's `maxInstances`.
    pub limit: u32,
    /// The names of the template's instances in the cluster, those being deleted included.
    pub in_cluster: BTreeSet<String>,
    /// The records that want one; the waiting coordinators are not among them.
    pub claims: Vec<Claim>,
    /// The coordinators that wait for a place.
    pub waiting: Vec<Waiting>,
    /// Whether the instance of a coordinator that is being replaced is not placed yet.
    pub recovering_unplaced: bool,
}

/// Who asks for a place.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Asks<'a> {
    /// The start of a worker.
    Worker,
    /// The waiting coordinator with this id.
    Coordinator(&'a str),
}

/// Why there is no place.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refused {
    /// All are taken.
    Full {
        /// How many there are.
        limit: u32,
    },
    /// A coordinator goes first.
    Hold,
}

impl Book {
    /// How many places are taken: each instance once, whether the cluster, a record or both name it.
    pub fn taken(&self) -> u32 {
        let mut names: BTreeSet<&str> = self.in_cluster.iter().map(String::as_str).collect();
        let mut unnamed = 0_usize;
        for claim in &self.claims {
            match claim {
                Claim::Named(name) => {
                    names.insert(name);
                }
                Claim::Unnamed => unnamed += 1,
            }
        }
        u32::try_from(names.len() + unnamed).unwrap_or(u32::MAX)
    }

    /// Whether a coordinator needs room, so that no worker is started (FR-015).
    pub fn hold(&self) -> bool {
        self.recovering_unplaced || !self.waiting.is_empty()
    }

    /// Whether who `asks` gets a place now.
    ///
    /// # Errors
    ///
    /// Why it does not.
    pub fn judge(&self, asks: Asks<'_>) -> Result<(), Refused> {
        if self.taken() >= self.limit {
            return Err(Refused::Full { limit: self.limit });
        }
        let goes = match asks {
            Asks::Worker => !self.hold(),
            Asks::Coordinator(id) => self
                .waiting
                .iter()
                .min_by_key(|waiting| (waiting.since, waiting.coordinator.as_str()))
                .is_some_and(|first| first.coordinator == id),
        };
        if goes {
            Ok(())
        } else {
            Err(Refused::Hold)
        }
    }
}
