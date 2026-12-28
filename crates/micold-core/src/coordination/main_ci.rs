//! The state of CI on the default branch of one repository (#2905, specs/2905-main-ci-event): the
//! newest result of each job of each workflow that runs on pushes, and what each coordinator was
//! told of it. Nothing here asks GitHub or a store.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

/// One run of a workflow on the default branch.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Run {
    /// GitHub's id, the same for each attempt.
    pub id: u64,
    /// The attempt whose result this is.
    pub attempt: u64,
    /// The id of its workflow.
    pub workflow: u64,
    /// Its number: of two runs of one workflow the higher one is newer.
    pub number: u64,
    /// The full commit.
    pub commit: String,
    /// Its page.
    pub url: String,
    /// When it was created, as GitHub writes it; a re-run keeps it.
    pub created_at: String,
}

/// The newest result of a job.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct JobResult {
    /// The run that gave it.
    pub run: Run,
    /// Whether it failed.
    pub failed: bool,
}

/// What is known of one workflow.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Workflow {
    /// Its name.
    pub name: String,
    /// Its jobs by name; the job without a name is `""`.
    pub jobs: BTreeMap<String, JobResult>,
}

/// A run that had not ended when it was last seen.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Live {
    /// The id of its workflow.
    pub workflow: u64,
    /// It ran; `false`: it only waited.
    pub running: bool,
}

/// A run whose result was taken.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Seen {
    /// The attempt whose result it was.
    pub attempt: u64,
    /// When the run was created.
    pub created_at: String,
}

/// A run with a result whose jobs are not read yet.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Unread {
    /// The run.
    pub run: Run,
    /// Whether it failed.
    pub failed: bool,
}

/// What is known of the default branch of one repository (data-model.md, *RepoState*).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RepoState {
    /// The default branch it is about.
    pub branch: String,
    /// Runs created before it do not count, but for the exceptions of research R4.
    pub since: String,
    /// The creation time of the newest run at the last complete list; none before the first.
    pub read_to: Option<String>,
    /// When the last complete list began, Unix seconds of our clock.
    pub listed_at: Option<i64>,
    /// Workflow id to whether it runs on pushes.
    pub ci: BTreeMap<u64, bool>,
    /// The runs last seen unfinished, by id.
    pub live: BTreeMap<u64, Live>,
    /// The runs whose result was taken, by id.
    pub seen: BTreeMap<u64, Seen>,
    /// The runs whose jobs are still to read.
    pub unread: Vec<Unread>,
    /// The workflows, by id.
    pub workflows: BTreeMap<u64, Workflow>,
    /// Coordinator id to workflow id to the jobs it was told of; no entry: not told as failing.
    pub told: BTreeMap<String, BTreeMap<u64, BTreeSet<String>>>,
}
