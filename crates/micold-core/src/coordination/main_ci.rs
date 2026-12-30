//! The state of CI on the default branch of one repository (#2905, specs/2905-main-ci-event): the
//! newest result of each job of each workflow that runs on pushes, and what each coordinator was
//! told of it. Nothing here asks GitHub or a store.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use super::message::clipped;
use crate::platform::local_time::rfc3339_utc;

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

/// How a run ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    /// GitHub says that it passed.
    Passed,
    /// GitHub says that it failed.
    Failed,
    /// GitHub says that it was cancelled, also when a job hit its time limit. Its jobs say whether it
    /// failed or has no result (research R5).
    Cancelled,
}

/// A run that ended and was taken.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Seen {
    /// The attempt that was taken.
    pub attempt: u64,
    /// When the run was created.
    pub created_at: String,
}

/// A run that ended and whose jobs are not read yet.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Unread {
    /// The run.
    pub run: Run,
    /// How it ended.
    pub outcome: Outcome,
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
    /// The runs that ended and were taken, by id.
    pub seen: BTreeMap<u64, Seen>,
    /// The runs whose jobs are still to read.
    pub unread: Vec<Unread>,
    /// The workflows, by id.
    pub workflows: BTreeMap<u64, Workflow>,
    /// Coordinator id to workflow id to the jobs it was told of; no entry: not told as failing.
    pub told: BTreeMap<String, BTreeMap<u64, BTreeSet<String>>>,
}

/// One request the watcher needs (research R2 to R5).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Request {
    /// A page of the newest runs of the branch.
    Runs {
        /// The page, from 1.
        page: u64,
        /// The runs on a page.
        per_page: u64,
    },
    /// A page of the branch's runs in progress.
    Running {
        /// The page, from 1.
        page: u64,
    },
    /// One run that left the lists, or an old one after a gap.
    Run {
        /// Its id.
        id: u64,
    },
    /// The look at one old run.
    Look {
        /// Its id.
        id: u64,
    },
    /// Whether a workflow has a run of a push on the branch.
    Workflow {
        /// Its id.
        id: u64,
    },
    /// The newest ended runs of one kind, at the first read.
    Newest {
        /// `push`, `schedule` or `workflow_dispatch`.
        event: &'static str,
    },
    /// A page of the jobs of one attempt.
    Jobs {
        /// The run.
        run: u64,
        /// The attempt.
        attempt: u64,
        /// The page, from 1.
        page: u64,
        /// An event can depend on them; the others wait for spare requests.
        urgent: bool,
    },
}

/// Which part of the request budget a request belongs to (plan.md, *The request budget*).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Share {
    /// Sent once in every cycle.
    Cycle,
    /// The look at an old run.
    Look,
    /// Everything else.
    Other,
    /// As [`Share::Other`], but only while much of that is left.
    Spare,
}

impl Request {
    /// The path and query for the repository `repo` (`owner/name`) and its default `branch`.
    pub fn path(&self, repo: &str, branch: &str) -> String {
        let branch = crate::review::pull_request::percent_encoded(branch);
        let of = |rest: String| format!("repos/{repo}/actions/{rest}");
        let list = "&exclude_pull_requests=true";
        match self {
            Self::Runs { page, per_page } => of(format!(
                "runs?branch={branch}&per_page={per_page}&page={page}{list}"
            )),
            Self::Running { page } => of(format!(
                "runs?branch={branch}&status=in_progress&per_page={LONG_PAGE}&page={page}{list}"
            )),
            Self::Run { id } | Self::Look { id } => of(format!("runs/{id}")),
            Self::Workflow { id } => of(format!(
                "workflows/{id}/runs?branch={branch}&event=push&per_page=1"
            )),
            Self::Newest { event } => of(format!(
                "runs?branch={branch}&event={event}&status=completed&per_page={SHORT_PAGE}{list}"
            )),
            Self::Jobs {
                run, attempt, page, ..
            } => of(format!(
                "runs/{run}/attempts/{attempt}/jobs?per_page={LONG_PAGE}&page={page}"
            )),
        }
    }

    /// The part of the budget it is taken from.
    pub fn share(&self) -> Share {
        match self {
            Self::Runs { page: 1, .. } | Self::Running { page: 1 } => Share::Cycle,
            Self::Look { .. } => Share::Look,
            Self::Jobs { urgent: false, .. } => Share::Spare,
            _ => Share::Other,
        }
    }

    /// Whether "not found" is an answer to it: the run or the workflow was deleted.
    pub fn may_be_missing(&self) -> bool {
        !matches!(
            self,
            Self::Runs { .. } | Self::Running { .. } | Self::Newest { .. }
        )
    }
}

/// What GitHub answered to a [`Request`].
#[derive(Debug, Clone, PartialEq)]
pub enum Answer {
    /// The body.
    Found(Value),
    /// Not found, where [`Request::may_be_missing`].
    Missing,
}

/// An answer that does not have the form GitHub documents.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Unreadable;

/// The runs a list names, with what of a run is needed here.
struct Listed {
    run: Run,
    /// The name of the workflow, or its file.
    name: String,
    /// The run gives the name of its workflow. One whose name is its title too may not: that is so when
    /// the workflow sets `run-name`.
    named: bool,
    event: String,
    branch: String,
    status: String,
    conclusion: String,
}

/// The kinds of runs that count (research R3).
const EVENTS: [&str; 3] = ["push", "schedule", "workflow_dispatch"];
/// The runs on a page of the list in a usual cycle.
const SHORT_PAGE: u64 = 30;
/// The most rows GitHub puts on a page.
const LONG_PAGE: u64 = 100;
const DAY: i64 = 24 * 60 * 60;
/// How long passed results are kept.
const KEPT_DAYS: i64 = 30;
/// The jobs an event names.
const NAMED_JOBS: usize = 20;
/// The bytes of a name in an event.
const NAME_BYTES: usize = 200;
/// The bytes of a workflow's name in a subject, so that the run's number stays.
const SUBJECT_NAME_BYTES: usize = 100;

fn listed(row: &Value) -> Result<Listed, Unreadable> {
    let text = |key: &str| row[key].as_str().unwrap_or_default().to_owned();
    let number = |key: &str| row[key].as_u64().ok_or(Unreadable);
    let created_at = text("created_at");
    if created_at.is_empty() {
        return Err(Unreadable);
    }
    let (name, path) = (text("name"), text("path"));
    let named = name != text("display_title");
    // Without the `@<ref>` that may follow it.
    let path = path.split('@').next().unwrap_or_default();
    let file = path.rsplit('/').next().unwrap_or_default().to_owned();
    Ok(Listed {
        run: Run {
            id: number("id")?,
            attempt: row["run_attempt"].as_u64().unwrap_or(1),
            workflow: number("workflow_id")?,
            number: number("run_number")?,
            commit: text("head_sha"),
            url: text("html_url"),
            created_at,
        },
        name: if named { name } else { file },
        named,
        event: text("event"),
        branch: text("head_branch"),
        status: text("status"),
        conclusion: text("conclusion"),
    })
}

fn rows(body: &Value) -> Result<Vec<Listed>, Unreadable> {
    let rows = body["workflow_runs"].as_array().ok_or(Unreadable)?;
    rows.iter().map(listed).collect()
}

impl Listed {
    fn ended(&self) -> bool {
        self.status == "completed"
    }

    /// How it ended; none when it has no result (spec, *Result*).
    fn outcome(&self) -> Option<Outcome> {
        match self.conclusion.as_str() {
            _ if !self.ended() => None,
            "success" => Some(Outcome::Passed),
            "failure" | "timed_out" | "startup_failure" => Some(Outcome::Failed),
            "cancelled" => Some(Outcome::Cancelled),
            _ => None,
        }
    }
}

impl Run {
    /// Its place among the runs of its workflow: the higher one is newer.
    fn age(&self) -> (u64, u64) {
        (self.number, self.attempt)
    }
}

/// One read of a repository: which requests are left, and what of the answers only it needs.
#[derive(Debug, Clone)]
pub struct Cycle {
    now: i64,
    /// Too long since the last complete list, or never: more is read (research R2).
    gap: bool,
    first: bool,
    /// The look at an old run is due.
    look: bool,
    /// When each run was last read by its id.
    looked: BTreeMap<u64, i64>,
    /// The lists are read back to it.
    bound: String,
    runs_page: Option<u64>,
    running_page: Option<u64>,
    /// The creation time of the newest run on the list.
    newest_run: Option<String>,
    /// The runs seen in this cycle.
    observed: BTreeSet<u64>,
    /// The workflows whose name was taken in this cycle.
    named: BTreeSet<u64>,
    /// The kinds whose newest runs are not asked for yet, and the ended runs found.
    newest_left: Vec<&'static str>,
    newest: Vec<(Run, Outcome, String)>,
    /// The lists of this cycle were read to their end.
    complete: bool,
    /// The jobs of one attempt read so far, and the pages.
    jobs: Vec<(String, String)>,
    jobs_of: Option<(u64, u64)>,
    jobs_page: u64,
}

impl Cycle {
    /// When each run was last read by its id, for the next cycle of this process.
    pub fn looked(self) -> BTreeMap<u64, i64> {
        self.looked
    }
}

/// Whom events are for, and how they name the repository.
#[derive(Debug, Clone, Copy)]
pub struct Reader<'a> {
    /// The coordinator's id.
    pub coordinator: &'a str,
    /// The identity of its project.
    pub project: &'a str,
    /// The repository's label in it.
    pub repository: &'a str,
}

/// An event for one coordinator (contracts/events.md).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Event {
    /// [`FAILED_EVENT`] or [`RECOVERED_EVENT`].
    pub event_type: &'static str,
    /// The subject.
    pub subject: String,
    /// The body, JSON.
    pub body: String,
}

/// The event of a job that broke.
pub const FAILED_EVENT: &str = "main_ci_failed";
/// The event of a workflow without a broken job.
pub const RECOVERED_EVENT: &str = "main_ci_recovered";

impl RepoState {
    /// Nothing known yet of `branch`: runs from 24 hours before `now` count.
    pub fn new(branch: &str, now: i64) -> Self {
        Self {
            branch: branch.to_owned(),
            since: rfc3339_utc(now - DAY),
            read_to: None,
            listed_at: None,
            ci: BTreeMap::new(),
            live: BTreeMap::new(),
            seen: BTreeMap::new(),
            unread: Vec::new(),
            workflows: BTreeMap::new(),
            told: BTreeMap::new(),
        }
    }

    /// Begins a read at `now`, where one begins `every` seconds. `look`: a look at an old run is due.
    /// `looked`: what [`Cycle::looked`] gave last.
    pub fn begin(&self, now: i64, every: i64, look: bool, looked: BTreeMap<u64, i64>) -> Cycle {
        let gap = self
            .listed_at
            .is_none_or(|at| (now - at) * 2 > every.max(1) * 3);
        let read_to = self.read_to.clone().unwrap_or_else(|| self.since.clone());
        let bound = if gap {
            read_to.min(rfc3339_utc(now - DAY))
        } else {
            read_to
        };
        Cycle {
            now,
            gap,
            first: self.read_to.is_none(),
            look,
            looked,
            bound,
            runs_page: Some(1),
            running_page: Some(1),
            newest_run: None,
            observed: BTreeSet::new(),
            named: BTreeSet::new(),
            newest_left: EVENTS.to_vec(),
            newest: Vec::new(),
            complete: false,
            jobs: Vec::new(),
            jobs_of: None,
            jobs_page: 1,
        }
    }

    /// The next request of `cycle`; none when all is read.
    pub fn next(&mut self, cycle: &mut Cycle) -> Option<Request> {
        if !cycle.complete {
            let left = self.next_of_lists(cycle);
            if left.is_some() {
                return left;
            }
            cycle.complete = true;
            self.listed_at = Some(cycle.now);
            let newest = cycle.newest_run.clone();
            self.read_to = newest
                .or(self.read_to.take())
                .or_else(|| Some(self.since.clone()));
        }
        if std::mem::take(&mut cycle.look) {
            let old = self.old_runs(cycle);
            let last = |id: &u64| (cycle.looked.get(id).copied(), *id);
            if let Some(id) = old.into_iter().min_by_key(last) {
                return Some(Request::Look { id });
            }
        }
        self.next_jobs(cycle)
    }

    fn next_of_lists(&mut self, cycle: &mut Cycle) -> Option<Request> {
        if let Some(page) = cycle.runs_page {
            let per_page = if cycle.gap { LONG_PAGE } else { SHORT_PAGE };
            return Some(Request::Runs { page, per_page });
        }
        if let Some(page) = cycle.running_page {
            return Some(Request::Running { page });
        }
        let mut running = self.live.iter().filter(|(_, live)| live.running);
        if let Some((id, _)) = running.find(|(id, _)| !cycle.observed.contains(id)) {
            return Some(Request::Run { id: *id });
        }
        if cycle.gap && !cycle.first {
            // One that was read since the last complete list is not read again, so that a gap that
            // takes more requests than there are is done in the end.
            let since = self.listed_at.unwrap_or(i64::MIN);
            let read = |id: &u64| cycle.looked.get(id).is_some_and(|at| *at > since);
            if let Some(id) = self.old_runs(cycle).into_iter().find(|id| !read(id)) {
                return Some(Request::Run { id });
            }
        }
        let unread = self.unread.iter().map(|u| u.run.workflow);
        let mut waiting = unread.chain(self.live.values().map(|live| live.workflow));
        if let Some(id) = waiting.find(|id| !self.ci.contains_key(id)) {
            return Some(Request::Workflow { id });
        }
        // A cancelled run may have no result, so it does not end the search for the newest one.
        let certain = |u: &Unread| u.outcome != Outcome::Cancelled;
        if cycle.first && !self.unread.iter().any(certain) {
            if let Some(event) = cycle.newest_left.first() {
                return Some(Request::Newest { event });
            }
            cycle.newest.sort_by(|a, b| {
                let key = |c: &(Run, Outcome, String)| (c.0.created_at.clone(), c.0.id);
                key(b).cmp(&key(a))
            });
            while let Some((run, outcome, name)) = cycle.newest.first().cloned() {
                match self.ci.get(&run.workflow) {
                    Some(true) => {
                        cycle.newest.remove(0);
                        self.name(cycle, run.workflow, (&name, false));
                        self.take_result(run, outcome);
                        if outcome != Outcome::Cancelled {
                            break;
                        }
                    }
                    Some(false) => {
                        cycle.newest.remove(0);
                    }
                    None => return Some(Request::Workflow { id: run.workflow }),
                }
            }
        }
        None
    }

    /// The runs that are on no list and whose new result is wanted: they hold a broken job, or only
    /// waited (research R4).
    fn old_runs(&self, cycle: &Cycle) -> BTreeSet<u64> {
        let jobs = self.workflows.values().flat_map(|w| w.jobs.values());
        let broken = jobs.filter(|job| job.failed).map(|job| job.run.id);
        let waiting = self.live.iter().filter(|(_, live)| !live.running);
        broken
            .chain(waiting.map(|(id, _)| *id))
            .filter(|id| !cycle.observed.contains(id))
            .collect()
    }

    fn next_jobs(&self, cycle: &mut Cycle) -> Option<Request> {
        let newest = |u: &&Unread| (u.run.created_at.clone(), u.run.id);
        let rank = |u: &&Unread| (u.outcome == Outcome::Failed, self.urgent(u), newest(u));
        let next = self.unread.iter().max_by_key(rank)?;
        let of = (next.run.id, next.run.attempt);
        if cycle.jobs_of != Some(of) {
            cycle.jobs_of = Some(of);
            cycle.jobs.clear();
            cycle.jobs_page = 1;
        }
        Some(Request::Jobs {
            run: of.0,
            attempt: of.1,
            page: cycle.jobs_page,
            urgent: self.urgent(next),
        })
    }

    /// Whether an event can depend on the jobs of `unread`: it failed or may have, or is newer than the result of
    /// a job that is broken or that a coordinator was told of.
    fn urgent(&self, unread: &Unread) -> bool {
        let workflow = unread.run.workflow;
        let mut jobs = self
            .workflows
            .get(&workflow)
            .into_iter()
            .flat_map(|w| &w.jobs);
        unread.outcome != Outcome::Passed
            || jobs.any(|(name, job)| {
                (job.failed || self.told_any(workflow, name)) && unread.run.age() > job.run.age()
            })
    }

    fn told_any(&self, workflow: u64, job: &str) -> bool {
        let mut told = self.told.values().filter_map(|of| of.get(&workflow));
        told.any(|jobs| jobs.contains(job))
    }

    /// Learns the `answer` to `request`, which [`Self::next`] gave.
    pub fn take(
        &mut self,
        cycle: &mut Cycle,
        request: &Request,
        answer: &Answer,
    ) -> Result<(), Unreadable> {
        let body = match answer {
            Answer::Found(body) => body,
            Answer::Missing => {
                self.take_missing(cycle, request);
                return Ok(());
            }
        };
        match request {
            Request::Runs { page, per_page } => {
                let rows = rows(body)?;
                let last = (rows.len() as u64) < *per_page
                    || rows.iter().any(|r| r.run.created_at < cycle.bound);
                cycle.runs_page = (!last).then_some(page + 1);
                for row in rows {
                    let created = Some(row.run.created_at.clone());
                    cycle.newest_run = cycle.newest_run.take().max(created);
                    self.take_listed(cycle, row);
                }
            }
            Request::Running { page } => {
                let rows = rows(body)?;
                cycle.running_page = (rows.len() as u64 >= LONG_PAGE).then_some(page + 1);
                for row in rows {
                    self.take_listed(cycle, row);
                }
            }
            Request::Run { id } | Request::Look { id } => {
                let row = listed(body)?;
                cycle.observed.insert(*id);
                cycle.looked.insert(*id, cycle.now);
                self.take_run(row);
            }
            Request::Workflow { id } => {
                let pushes = body["total_count"].as_u64().ok_or(Unreadable)?;
                self.take_workflow(*id, pushes > 0);
            }
            Request::Newest { event } => {
                for row in rows(body)? {
                    if let (Some(outcome), true) = (row.outcome(), self.on_branch(&row)) {
                        if row.event == "push" {
                            self.ci.insert(row.run.workflow, true);
                        }
                        cycle.newest.push((row.run, outcome, row.name));
                    }
                }
                cycle.newest_left.retain(|left| left != event);
            }
            Request::Jobs { run, attempt, .. } => {
                let total = body["total_count"].as_u64().ok_or(Unreadable)?;
                let rows = body["jobs"].as_array().ok_or(Unreadable)?;
                for job in rows {
                    let name = job["name"].as_str().ok_or(Unreadable)?.to_owned();
                    let result = job["conclusion"].as_str().unwrap_or_default().to_owned();
                    cycle.jobs.push((name, result));
                }
                cycle.jobs_page += 1;
                if rows.is_empty() || cycle.jobs.len() as u64 >= total {
                    cycle.jobs_of = None;
                    self.take_jobs((*run, *attempt), &std::mem::take(&mut cycle.jobs));
                }
            }
        }
        Ok(())
    }

    fn take_missing(&mut self, cycle: &mut Cycle, request: &Request) {
        match request {
            // It stays seen: a list that still has the run would ask for its jobs in each cycle.
            Request::Jobs { run, .. } => self.unread.retain(|u| u.run.id != *run),
            Request::Run { id } | Request::Look { id } => {
                // The run was deleted. A job that it broke stays broken until it passes (FR-008).
                cycle.observed.insert(*id);
                cycle.looked.insert(*id, cycle.now);
                self.live.remove(id);
                self.seen.remove(id);
                self.unread.retain(|u| u.run.id != *id);
            }
            Request::Workflow { id } => self.take_workflow(*id, false),
            Request::Runs { .. } | Request::Running { .. } | Request::Newest { .. } => {}
        }
    }

    fn take_workflow(&mut self, id: u64, ci: bool) {
        self.ci.insert(id, ci);
        if !ci {
            let (gone, kept) = std::mem::take(&mut self.unread)
                .into_iter()
                .partition(|u| u.run.workflow == id);
            self.unread = kept;
            for unread in gone {
                self.seen.remove(&unread.run.id);
            }
            self.live.retain(|_, live| live.workflow != id);
            self.workflows.remove(&id);
        }
    }

    fn on_branch(&self, row: &Listed) -> bool {
        row.branch == self.branch && EVENTS.contains(&row.event.as_str())
    }

    /// Learns the `name` of a workflow: the one the newest run of a cycle gives (`named`). Its file
    /// stands in until a run gives one.
    fn name(&mut self, cycle: &mut Cycle, workflow: u64, (name, named): (&str, bool)) {
        let known = &mut self.workflows.entry(workflow).or_default().name;
        if (named && cycle.named.insert(workflow)) || known.is_empty() {
            name.clone_into(known);
        }
    }

    /// Learns a run of a list, if it counts (FR-008).
    fn take_listed(&mut self, cycle: &mut Cycle, row: Listed) {
        if !self.on_branch(&row) {
            return;
        }
        let (id, workflow) = (row.run.id, row.run.workflow);
        if row.event == "push" {
            self.ci.insert(workflow, true);
        }
        if self.ci.get(&workflow) == Some(&false) {
            return;
        }
        let known =
            self.seen.contains_key(&id) || self.live.contains_key(&id) || self.breaks(id, workflow);
        // After a gap the list goes behind what was read before: what ended there was taken then.
        let before = cycle.gap && row.ended() && row.run.created_at < cycle.bound;
        if !known && (row.run.created_at < self.since || before) {
            return;
        }
        cycle.observed.insert(id);
        self.name(cycle, workflow, (&row.name, row.named));
        self.take_run(row);
    }

    /// Whether the run holds a broken job.
    fn breaks(&self, id: u64, workflow: u64) -> bool {
        let of = self.workflows.get(&workflow);
        let mut jobs = of.into_iter().flat_map(|w| w.jobs.values());
        jobs.any(|job| job.failed && job.run.id == id)
    }

    /// Learns a run that counts.
    fn take_run(&mut self, row: Listed) {
        if !row.ended() {
            let live = Live {
                workflow: row.run.workflow,
                running: row.status == "in_progress",
            };
            self.live.insert(row.run.id, live);
            return;
        }
        self.live.remove(&row.run.id);
        if let Some(outcome) = row.outcome() {
            self.take_result(row.run, outcome);
        }
    }

    fn take_result(&mut self, run: Run, outcome: Outcome) {
        let seen = self.seen.get(&run.id);
        if seen.is_some_and(|seen| seen.attempt >= run.attempt) {
            return;
        }
        let seen = Seen {
            attempt: run.attempt,
            created_at: run.created_at.clone(),
        };
        self.seen.insert(run.id, seen);
        // A cancelled attempt may have no result, and then the one before it still counts.
        if outcome != Outcome::Cancelled {
            self.unread.retain(|u| u.run.id != run.id);
        }
        self.unread.push(Unread { run, outcome });
    }

    /// Learns the jobs of an attempt, all of them (research R5).
    fn take_jobs(&mut self, (id, attempt): (u64, u64), jobs: &[(String, String)]) {
        let is = |u: &Unread| (u.run.id, u.run.attempt) == (id, attempt);
        let Some(at) = self.unread.iter().position(is) else {
            return;
        };
        let Unread { run, outcome } = self.unread.remove(at);
        let ends_as_failed = |how: &str| matches!(how, "failure" | "timed_out");
        let failed = match outcome {
            Outcome::Passed => false,
            Outcome::Failed => true,
            Outcome::Cancelled if jobs.iter().any(|(_, how)| ends_as_failed(how)) => true,
            Outcome::Cancelled => return,
        };
        let mut results: BTreeMap<&str, bool> = BTreeMap::new();
        for (name, conclusion) in jobs {
            let job_failed = match (failed, conclusion.as_str()) {
                (_, "" | "skipped") => continue,
                (false, _) | (true, "success") => false,
                (true, "failure" | "timed_out" | "cancelled") => true,
                (true, _) => continue,
            };
            *results.entry(name).or_default() |= job_failed;
        }
        if !failed || !results.values().any(|failed| *failed) {
            results.insert("", failed);
        }
        let known = &mut self.workflows.entry(run.workflow).or_default().jobs;
        for (name, failed) in results {
            let newer = known.get(name).is_some_and(|job| job.run.age() > run.age());
            if !newer {
                let run = run.clone();
                known.insert(name.to_owned(), JobResult { run, failed });
            }
        }
    }

    /// Whether all that an event about `workflow` depends on is known (data-model.md, *Settled*).
    fn settled(&self, cycle: &Cycle, workflow: u64) -> bool {
        let mut unread = self.unread.iter().filter(|u| u.run.workflow == workflow);
        cycle.complete && !unread.any(|u| self.urgent(u))
    }

    /// The events for `reader`, which count as told from now on (data-model.md, *Transitions*).
    pub fn tell(&mut self, cycle: &Cycle, reader: Reader<'_>) -> Vec<Event> {
        let mut events = Vec::new();
        for (id, workflow) in &self.workflows {
            if !self.settled(cycle, *id) {
                continue;
            }
            let failed = |(_, job): &(&String, &JobResult)| job.failed;
            let broken: BTreeSet<String> = workflow
                .jobs
                .iter()
                .filter(failed)
                .map(|(name, _)| name.clone())
                .collect();
            let about = About {
                reader,
                branch: &self.branch,
                workflow,
            };
            let told = self.told.entry(reader.coordinator.to_owned()).or_default();
            let known = told.get(id).cloned().unwrap_or_default();
            if broken.is_empty() {
                events.extend(about.recovered(&known));
                told.remove(id);
            } else {
                events.extend(about.failed(&broken, &known));
                told.insert(*id, &known | &broken);
            }
        }
        events
    }

    /// Drops what no later event needs: what `cycle` did not see and is old, and what was told to
    /// coordinators that are not among `coordinators`, all there are (research R6).
    pub fn prune(&mut self, cycle: &Cycle, coordinators: &BTreeSet<String>) {
        self.told.retain(|id, _| coordinators.contains(id));
        if !cycle.complete {
            return;
        }
        let old = rfc3339_utc(cycle.now - KEPT_DAYS * DAY);
        let day_ago = rfc3339_utc(cycle.now - DAY);
        let mut unread = std::mem::take(&mut self.unread);
        unread.retain(|u| u.run.created_at >= old || self.urgent(u));
        self.unread = unread;
        let mut workflows = std::mem::take(&mut self.workflows);
        for (id, workflow) in &mut workflows {
            workflow.jobs.retain(|name, job| {
                job.failed || job.run.created_at >= old || self.told_any(*id, name)
            });
        }
        self.workflows = workflows;
        let mut kept = cycle.observed.clone();
        kept.extend(self.unread.iter().map(|u| u.run.id));
        let jobs = self.workflows.values().flat_map(|w| w.jobs.values());
        kept.extend(jobs.filter(|job| job.failed).map(|job| job.run.id));
        self.seen
            .retain(|id, seen| seen.created_at >= day_ago || kept.contains(id));
    }
}

/// What an event is about.
struct About<'a> {
    reader: Reader<'a>,
    branch: &'a str,
    workflow: &'a Workflow,
}

/// `name` as an event gives it: without control characters, which JSON writes six times as long, and
/// not too long.
fn shown(name: &str) -> String {
    let plain: String = name
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    clipped(&plain, NAME_BYTES).to_owned()
}

impl About<'_> {
    /// The newest run among the results of `jobs`.
    fn newest_run<'j>(&self, jobs: impl Iterator<Item = &'j String>) -> Option<&Run> {
        jobs.filter_map(|name| self.workflow.jobs.get(name))
            .map(|job| &job.run)
            .max_by_key(|run| run.age())
    }

    fn event(&self, event_type: &'static str, run: &Run, more: Value) -> Event {
        let workflow = shown(&self.workflow.name);
        let subject = format!(
            "{event_type} {} {} #{}",
            self.reader.repository,
            clipped(&workflow, SUBJECT_NAME_BYTES),
            run.number
        );
        let mut body = json!({
            "type": event_type,
            "project": self.reader.project,
            "repository": self.reader.repository,
            "workflow": workflow,
            "branch": self.branch,
            "run": {"number": run.number, "url": run.url},
            "commit": run.commit,
        });
        if let (Some(body), Value::Object(more)) = (body.as_object_mut(), more) {
            body.extend(more);
        }
        Event {
            event_type,
            subject,
            body: body.to_string(),
        }
    }

    /// `main_ci_recovered` when the jobs the coordinator was `told` of have all passed; none when it was
    /// told of none.
    fn recovered(&self, told: &BTreeSet<String>) -> Option<Event> {
        let run = self.newest_run(told.iter())?;
        let meaning = format!(
            "No job of this workflow is known to fail on the default branch any more; \"run\" is the \
             newest run in which a job passed that was failing. The runtime starts nothing by itself. A \
             later failure is told with {FAILED_EVENT} again."
        );
        Some(self.event(RECOVERED_EVENT, run, json!({ "meaning": meaning })))
    }

    /// `main_ci_failed` for the `broken` jobs, of which the coordinator was `told` some.
    fn failed(&self, broken: &BTreeSet<String>, told: &BTreeSet<String>) -> Option<Event> {
        let is_new = |name: &&String| !told.contains(*name);
        let run = self.newest_run(broken.iter().filter(is_new))?;
        // The sets are in the order of the names, the job without one first.
        let order = broken.iter().filter(is_new);
        let order = order.chain(broken.iter().filter(|name| told.contains(*name)));
        let jobs: Vec<Value> = order
            .take(NAMED_JOBS)
            .map(|name| {
                let shown = (!name.is_empty()).then(|| shown(name));
                json!({"name": shown, "new": is_new(&name)})
            })
            .collect();
        let nameless = match (broken.contains(""), told.contains("")) {
            (false, _) => "",
            (true, false) => {
                " The entry without a name says that a run failed without a failed job, as one that could \
                 not start; that is new."
            }
            (true, true) => {
                " The entry without a name says that a run failed without a failed job, as one that could \
                 not start; you were told of that before."
            }
        };
        let meaning = format!(
            "This workflow fails on the default branch. The jobs with \"new\": true are the ones you were \
             not told of before; \"run\" is the newest run in which one of them failed.{nameless} The \
             runtime starts no fix by itself: look at the run and decide. You are not told of the same \
             failure again. When all its jobs pass, {RECOVERED_EVENT} follows."
        );
        let more = json!({
            "already_failing": !told.is_empty(),
            "failed_jobs": jobs,
            "more_failed_jobs": broken.len().saturating_sub(NAMED_JOBS),
            "meaning": meaning,
        });
        Some(self.event(FAILED_EVENT, run, more))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::coordination::message::MAX_BODY_BYTES;

    /// 2026-12-28T10:00:00Z.
    const NOW: i64 = 1_798_452_000;
    const CI: u64 = 7;
    const READER: Reader<'static> = Reader {
        coordinator: "c1",
        project: "remote:github.com/octo/repo",
        repository: "repo",
    };

    fn iso(at: i64) -> String {
        rfc3339_utc(at)
    }

    /// GitHub as far as the requests here read it.
    struct Hub {
        now: i64,
        runs: BTreeMap<u64, Value>,
        jobs: BTreeMap<(u64, u64), Vec<(String, &'static str)>>,
        /// The workflows with a past run of a push.
        pushed: BTreeSet<u64>,
        deleted: BTreeSet<u64>,
        asked: Vec<Request>,
        looked: BTreeMap<u64, i64>,
        look: bool,
        state: RepoState,
    }

    impl Hub {
        fn new() -> Self {
            Self {
                now: NOW,
                runs: BTreeMap::new(),
                jobs: BTreeMap::new(),
                pushed: BTreeSet::new(),
                deleted: BTreeSet::new(),
                asked: Vec::new(),
                looked: BTreeMap::new(),
                look: false,
                state: RepoState::new("main", NOW),
            }
        }

        /// The run `id` of the workflow [`CI`], created `ago` seconds before [`NOW`], with its number.
        fn run(&mut self, id: u64, ago: i64) -> &mut Value {
            let run = json!({"id": id, "run_attempt": 1, "workflow_id": CI, "run_number": id,
                "name": "CI", "event": "push", "head_branch": "main", "head_sha": format!("sha{id}"),
                "html_url": format!("https://github.com/octo/repo/actions/runs/{id}"),
                "status": "queued", "conclusion": null, "created_at": iso(NOW - ago)});
            self.runs.insert(id, run);
            self.runs.get_mut(&id).unwrap()
        }

        fn set(&mut self, id: u64, key: &str, value: Value) {
            self.runs.get_mut(&id).unwrap()[key] = value;
        }

        /// Ends the attempt of `id` that runs, with `jobs`.
        fn end(&mut self, id: u64, conclusion: &str, jobs: &[(&str, &'static str)]) {
            let attempt = self.runs[&id]["run_attempt"].as_u64().unwrap();
            let jobs = jobs.iter().map(|(name, how)| ((*name).to_owned(), *how));
            self.jobs.insert((id, attempt), jobs.collect());
            self.set(id, "status", json!("completed"));
            self.set(id, "conclusion", json!(conclusion));
        }

        /// A run that was created `ago` and ended.
        fn ended(&mut self, id: u64, ago: i64, conclusion: &str, jobs: &[(&str, &'static str)]) {
            self.run(id, ago);
            self.end(id, conclusion, jobs);
        }

        fn again(&mut self, id: u64, attempt: u64) {
            self.set(id, "run_attempt", json!(attempt));
            self.set(id, "status", json!("in_progress"));
            self.set(id, "conclusion", Value::Null);
        }

        fn list(&self, keep: impl Fn(&Value) -> bool, page: u64, size: u64) -> Answer {
            let mut rows: Vec<&Value> = self.runs.values().filter(|r| keep(r)).collect();
            rows.sort_by_key(|r| std::cmp::Reverse(r["created_at"].as_str().unwrap().to_owned()));
            let from = rows.iter().skip(((page - 1) * size) as usize);
            let shown: Vec<&&Value> = from.take(size as usize).collect();
            Answer::Found(json!({"total_count": rows.len(), "workflow_runs": shown}))
        }

        fn answer(&self, request: &Request) -> Answer {
            match request {
                Request::Runs { page, per_page } => self.list(|_| true, *page, *per_page),
                Request::Running { page } => {
                    self.list(|r| r["status"] == "in_progress", *page, 100)
                }
                Request::Run { id } | Request::Look { id } => {
                    let run = self.runs.get(id).filter(|_| !self.deleted.contains(id));
                    run.map_or(Answer::Missing, |run| Answer::Found(run.clone()))
                }
                Request::Workflow { id } => {
                    let count = u8::from(self.pushed.contains(id));
                    Answer::Found(json!({"total_count": count, "workflow_runs": []}))
                }
                Request::Newest { event } => {
                    let of = |r: &Value| r["event"] == *event && r["status"] == "completed";
                    self.list(of, 1, 30)
                }
                Request::Jobs {
                    run, attempt, page, ..
                } => {
                    if self.deleted.contains(run) {
                        return Answer::Missing;
                    }
                    let jobs = &self.jobs[&(*run, *attempt)];
                    let from = jobs.iter().skip((*page as usize - 1) * 100).take(100);
                    let shown: Vec<Value> = from
                        .map(|(name, how)| json!({"name": name, "conclusion": how}))
                        .collect();
                    Answer::Found(json!({"total_count": jobs.len(), "jobs": shown}))
                }
            }
        }

        /// One cycle, 40 seconds after the last, that sends at most `most` requests.
        fn read_part(&mut self, most: usize) -> Cycle {
            self.now += 40;
            self.asked.clear();
            let looked = std::mem::take(&mut self.looked);
            let mut cycle = self.state.begin(self.now, 40, self.look, looked);
            while self.asked.len() < most {
                let Some(request) = self.state.next(&mut cycle) else {
                    break;
                };
                let answer = self.answer(&request);
                self.state.take(&mut cycle, &request, &answer).unwrap();
                self.asked.push(request);
            }
            self.looked = cycle.clone().looked();
            cycle
        }

        /// One whole cycle, and the bodies of its events for `c1`.
        fn read(&mut self) -> Vec<Value> {
            let cycle = self.read_part(999);
            let events = self.state.tell(&cycle, READER);
            self.state
                .prune(&cycle, &["c1".to_owned(), "c2".to_owned()].into());
            let body = |e: Event| serde_json::from_str(&e.body).unwrap();
            events.into_iter().map(body).collect()
        }

        fn broken(&self) -> Vec<&str> {
            let jobs = self.state.workflows.values().flat_map(|w| &w.jobs);
            jobs.filter(|(_, job)| job.failed)
                .map(|(name, _)| name.as_str())
                .collect()
        }

        /// The runs whose jobs were read, in order.
        fn jobs_read(&self) -> Vec<u64> {
            let run = |r: &Request| match r {
                Request::Jobs { run, .. } => Some(*run),
                _ => None,
            };
            self.asked.iter().filter_map(run).collect()
        }
    }

    /// The names of an event's jobs, a new one with a `+`.
    fn jobs_of(event: &Value) -> Vec<String> {
        let jobs = event["failed_jobs"].as_array().unwrap();
        let name = |job: &Value| {
            let new = if job["new"] == true { "+" } else { "" };
            format!("{new}{}", job["name"].as_str().unwrap_or("-"))
        };
        jobs.iter().map(name).collect()
    }

    const LINT: &[(&str, &str)] = &[("lint", "failure"), ("e2e", "success")];
    const GOOD: &[(&str, &str)] = &[("lint", "success"), ("e2e", "success")];
    /// A job hit its time limit, and the one that sums up failed for it.
    const SLOW: &[(&str, &str)] = &[("slow", "cancelled"), ("all", "failure")];

    #[test]
    fn requests_name_the_repository_and_the_encoded_branch() {
        let path = |request: Request| request.path("octo/repo", "rel/1 x");
        let runs = Request::Runs {
            page: 2,
            per_page: 30,
        };
        assert_eq!(
            path(runs),
            "repos/octo/repo/actions/runs?branch=rel%2F1%20x&per_page=30&page=2&exclude_pull_requests=true"
        );
        assert_eq!(
            path(Request::Running { page: 1 }),
            "repos/octo/repo/actions/runs?branch=rel%2F1%20x&status=in_progress&per_page=100&page=1\
             &exclude_pull_requests=true"
        );
        assert_eq!(
            path(Request::Look { id: 5 }),
            "repos/octo/repo/actions/runs/5"
        );
        assert_eq!(
            path(Request::Workflow { id: 7 }),
            "repos/octo/repo/actions/workflows/7/runs?branch=rel%2F1%20x&event=push&per_page=1"
        );
        let newest = path(Request::Newest { event: "schedule" });
        assert!(
            newest.contains("&event=schedule&status=completed&per_page=30"),
            "{newest}"
        );
        let jobs = Request::Jobs {
            run: 5,
            attempt: 2,
            page: 1,
            urgent: true,
        };
        assert_eq!(
            path(jobs),
            "repos/octo/repo/actions/runs/5/attempts/2/jobs?per_page=100&page=1"
        );
    }

    #[test]
    fn a_failed_run_is_told_with_its_run_commit_and_jobs() {
        let mut hub = Hub::new();
        hub.ended(1, 900, "success", GOOD);
        assert_eq!(hub.read(), [Value::Null; 0]);
        hub.run(2, 60);
        assert_eq!(hub.read(), [Value::Null; 0], "it waits");
        hub.set(2, "status", json!("in_progress"));
        assert_eq!(hub.read(), [Value::Null; 0], "it runs");
        hub.end(
            2,
            "failure",
            &[
                ("lint", "failure"),
                ("e2e", "timed_out"),
                ("docs", "skipped"),
                ("x", "cancelled"),
                ("y", "success"),
            ],
        );
        let events = hub.read();
        assert_eq!(events.len(), 1);
        let event = &events[0];
        assert_eq!(jobs_of(event), ["+e2e", "+lint", "+x"]);
        assert_eq!(event["type"], "main_ci_failed");
        assert_eq!(event["project"], "remote:github.com/octo/repo");
        assert_eq!(event["repository"], "repo");
        assert_eq!(event["workflow"], "CI");
        assert_eq!(event["branch"], "main");
        let url = "https://github.com/octo/repo/actions/runs/2";
        assert_eq!(event["run"], json!({"number": 2, "url": url}));
        assert_eq!(event["commit"], "sha2");
        assert_eq!(event["already_failing"], false);
        assert_eq!(event["more_failed_jobs"], 0);
        let meaning = event["meaning"].as_str().unwrap();
        for part in [
            "starts no fix",
            "main_ci_recovered",
            "not told of the same failure",
        ] {
            assert!(meaning.contains(part), "{meaning}");
        }
        assert!(!meaning.contains("without a name"), "{meaning}");
    }

    #[test]
    fn runs_that_are_none_of_the_branch_or_have_no_result_change_nothing() {
        let mut hub = Hub::new();
        for (id, key, value) in [
            (1, "event", "pull_request"),
            (2, "event", "dynamic"),
            (3, "head_branch", "feat"),
        ] {
            hub.ended(id, 100, "failure", LINT);
            hub.set(id, key, json!(value));
        }
        for (id, how) in [(4, "skipped"), (5, "action_required")] {
            hub.ended(id, 100, how, LINT);
        }
        assert_eq!(hub.read(), [Value::Null; 0]);
        assert_eq!(hub.jobs_read(), [0; 0]);
        assert!(hub.state.seen.is_empty() && hub.state.live.is_empty());
        // Nothing with a result: the next cycle is no first read all the same.
        hub.read();
        assert_eq!(hub.asked.len(), 2, "{:?}", hub.asked);
    }

    #[test]
    fn a_workflow_without_a_push_is_asked_about_once_and_left_out() {
        let mut hub = Hub::new();
        hub.pushed.insert(9);
        for (id, workflow) in [(1, 8), (2, 9), (3, 8)] {
            hub.ended(id, 100, "failure", LINT);
            hub.set(id, "workflow_id", json!(workflow));
            hub.set(id, "event", json!("schedule"));
        }
        let events = hub.read();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0]["run"]["number"], 2);
        let asks = |hub: &Hub| {
            let of = |r: &&Request| matches!(r, Request::Workflow { .. });
            hub.asked.iter().filter(of).count()
        };
        assert_eq!(asks(&hub), 2);
        hub.read();
        assert_eq!(asks(&hub), 0);
        assert!(!hub.state.seen.contains_key(&1) && !hub.state.workflows.contains_key(&8));
        // A push of it makes it count.
        hub.ended(4, 0, "failure", LINT);
        hub.set(4, "workflow_id", json!(8));
        assert!(hub.read().iter().any(|e| e["run"]["number"] == 4));
    }

    #[test]
    fn a_cancelled_run_with_a_failed_job_has_failed() {
        for how in ["failure", "timed_out"] {
            let mut hub = Hub::new();
            hub.ended(1, 900, "failure", LINT);
            hub.read();
            let jobs = [
                ("lint", "success"),
                ("e2e", "cancelled"),
                ("all", how),
                ("docs", "skipped"),
            ];
            hub.ended(2, 0, "cancelled", &jobs);
            let events = hub.read();
            assert_eq!(types(&events), ["main_ci_failed 2"], "{how}");
            assert_eq!(jobs_of(&events[0]), ["+all", "+e2e"], "lint passed");
            assert_eq!(hub.read(), [Value::Null; 0], "once");
        }
    }

    #[test]
    fn a_cancelled_run_without_a_failed_job_changes_nothing_and_is_read_once() {
        let mut hub = Hub::new();
        hub.ended(1, 900, "failure", LINT);
        hub.read();
        let before = hub.state.workflows.clone();
        // One was replaced while it waited, one was stopped by hand.
        hub.ended(2, 0, "cancelled", &[]);
        let stopped = &[("lint", "success"), ("e2e", "cancelled"), ("x", "skipped")];
        hub.ended(3, -10, "cancelled", stopped);
        assert_eq!(hub.read(), [Value::Null; 0]);
        assert_eq!(hub.jobs_read(), [3, 2]);
        assert_eq!(hub.state.workflows, before);
        hub.read();
        assert_eq!(hub.asked.len(), 2, "{:?}", hub.asked);
        // Started again it is a run like any other.
        hub.again(3, 2);
        hub.end(3, "success", GOOD);
        assert_eq!(types(&hub.read()), ["main_ci_recovered 3"]);
    }

    #[test]
    fn a_cancelled_attempt_leaves_the_result_of_an_earlier_one() {
        let mut hub = Hub::new();
        hub.ended(1, 900, "failure", LINT);
        hub.read_part(2);
        // The jobs of attempt 1 are not read yet when attempt 2 was stopped.
        hub.again(1, 2);
        hub.end(1, "cancelled", &[("lint", "cancelled"), ("e2e", "success")]);
        assert_eq!(jobs_of(&hub.read()[0]), ["+lint"]);
        assert_eq!(hub.jobs_read(), [1, 1]);
    }

    #[test]
    fn nothing_is_told_while_a_cancelled_run_is_not_read() {
        let mut hub = Hub::new();
        hub.ended(1, 900, "success", GOOD);
        hub.read();
        hub.ended(2, 10, "cancelled", SLOW);
        hub.ended(3, 0, "failure", LINT);
        // Only the jobs of the failed run are read, and the cancelled one may have broken others.
        let part = hub.read_part(3);
        assert_eq!(hub.jobs_read(), [3]);
        assert_eq!(hub.state.tell(&part, READER), []);
        let events = hub.read();
        assert_eq!(types(&events), ["main_ci_failed 3"]);
        assert_eq!(jobs_of(&events[0]), ["+all", "+lint", "+slow"]);
    }

    #[test]
    fn a_cancelled_run_that_broke_other_jobs_is_no_recovery() {
        let mut hub = Hub::new();
        hub.ended(1, 900, "failure", LINT);
        hub.read();
        hub.ended(2, 0, "success", GOOD);
        hub.ended(3, -10, "cancelled", SLOW);
        let part = hub.read_part(2);
        assert_eq!(hub.state.tell(&part, READER), []);
        assert_eq!(hub.state.unread.len(), 2);
        // Main is not well: the newer run broke other jobs.
        let events = hub.read();
        assert_eq!(types(&events), ["main_ci_failed 3"]);
        assert_eq!(jobs_of(&events[0]), ["+all", "+slow"]);
        let urgent = |r: &Request| matches!(r, Request::Jobs { urgent: true, .. });
        assert!(hub.asked[2..].iter().all(urgent), "{:?}", hub.asked);
    }

    #[test]
    fn a_job_that_a_run_skips_keeps_its_result() {
        let mut hub = Hub::new();
        hub.ended(1, 900, "failure", LINT);
        hub.ended(
            2,
            800,
            "success",
            &[("lint", "skipped"), ("e2e", "neutral")],
        );
        hub.read();
        assert_eq!(hub.broken(), ["lint"]);
        // What a passed run tolerates has passed.
        hub.ended(3, 0, "success", &[("lint", "failure")]);
        hub.read();
        assert_eq!(hub.broken(), [""; 0]);
    }

    #[test]
    fn a_failed_run_without_a_failed_job_has_one_without_a_name() {
        for how in ["startup_failure", "failure", "timed_out"] {
            let mut hub = Hub::new();
            hub.ended(1, 900, how, &[("e2e", "success"), ("odd", "neutral")]);
            let events = hub.read();
            assert_eq!(jobs_of(&events[0]), ["+-"], "{how}");
            assert_eq!(events[0]["failed_jobs"][0]["name"], Value::Null);
            let meaning = events[0]["meaning"].as_str().unwrap();
            assert!(meaning.contains("that is new"), "{meaning}");
            // A run that fails in a job says nothing about it; one that passes ends it.
            hub.ended(2, 0, "failure", LINT);
            hub.read();
            assert_eq!(hub.broken(), ["", "lint"]);
            hub.ended(3, -50, "success", &[]);
            hub.read();
            assert_eq!(hub.broken(), ["lint"]);
        }
    }

    #[test]
    fn a_name_twice_in_a_run_has_failed_when_one_of_them_did() {
        let mut hub = Hub::new();
        hub.ended(
            1,
            90,
            "failure",
            &[("lint", "failure"), ("lint", "success")],
        );
        hub.read();
        assert_eq!(hub.broken(), ["lint"]);
    }

    #[test]
    fn the_first_read_goes_back_a_day() {
        let mut hub = Hub::new();
        for id in 1..=150 {
            hub.ended(id, 80_000 - id as i64, "success", GOOD);
        }
        hub.ended(151, DAY + 100, "failure", LINT);
        hub.ended(152, 82_000, "failure", LINT);
        hub.set(152, "run_number", json!(0));
        let events = hub.read();
        let pages = |hub: &Hub| {
            let of = |r: &&Request| matches!(r, Request::Runs { per_page: 100, .. });
            hub.asked.iter().filter(of).count()
        };
        assert_eq!(pages(&hub), 2);
        assert!(!hub.state.seen.contains_key(&151), "older than a day");
        assert_eq!(hub.state.seen.len(), 151);
        // All passed since in newer runs.
        assert_eq!(events, [Value::Null; 0]);
        assert_eq!(
            hub.jobs_read()[..2],
            [152, 150],
            "the failed one first, then the newest"
        );
    }

    #[test]
    fn the_first_read_without_a_result_in_a_day_takes_the_newest_one_there_is() {
        let mut hub = Hub::new();
        hub.ended(1, 5 * DAY, "failure", &[("old", "failure")]);
        hub.ended(2, 3 * DAY, "failure", LINT);
        hub.set(2, "event", json!("workflow_dispatch"));
        hub.ended(3, 2 * DAY, "failure", LINT);
        hub.set(3, "event", json!("schedule"));
        hub.set(3, "workflow_id", json!(8));
        hub.ended(4, DAY + 9, "cancelled", &[]);
        let events = hub.read();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0]["run"]["number"], 2);
        assert_eq!(hub.broken(), ["lint"]);
        hub.read();
        assert_eq!(hub.asked.len(), 2, "only once: {:?}", hub.asked);
    }

    #[test]
    fn the_first_read_takes_the_cancelled_runs_after_the_newest_one_that_ended_by_itself() {
        let mut hub = Hub::new();
        hub.ended(1, 5 * DAY, "cancelled", &[("old", "failure")]);
        hub.ended(2, 4 * DAY, "success", GOOD);
        hub.ended(3, 3 * DAY, "cancelled", SLOW);
        hub.set(3, "event", json!("schedule"));
        // One of the last day that was replaced ends no search.
        hub.ended(4, 900, "cancelled", &[]);
        let events = hub.read();
        assert_eq!(types(&events), ["main_ci_failed 3"]);
        assert_eq!(jobs_of(&events[0]), ["+all", "+slow"]);
        assert_eq!(hub.jobs_read(), [4, 3, 2]);
        hub.read();
        assert_eq!(hub.asked.len(), 2, "only once: {:?}", hub.asked);
    }

    #[test]
    fn a_usual_cycle_reads_pages_back_to_the_last_run() {
        let mut hub = Hub::new();
        hub.ended(1, 900, "success", GOOD);
        hub.read();
        for id in 2..=70 {
            hub.ended(id, 100 - id as i64, "success", GOOD);
        }
        hub.read();
        let pages: Vec<&Request> = hub.asked.iter().take(4).collect();
        let page = |page| Request::Runs { page, per_page: 30 };
        assert_eq!(
            pages,
            [&page(1), &page(2), &page(3), &Request::Running { page: 1 }]
        );
        assert_eq!(hub.state.seen.len(), 70);
        hub.read();
        assert_eq!(hub.asked.len(), 2);
    }

    #[test]
    fn after_a_gap_the_runs_of_a_day_and_all_old_runs_are_read_again() {
        let mut hub = Hub::new();
        hub.ended(1, 80_000, "failure", LINT);
        hub.run(2, 79_000);
        for id in 3..=110 {
            hub.ended(id, 70_000 - id as i64, "success", &[("e2e", "success")]);
        }
        hub.read();
        assert_eq!(hub.broken(), ["lint"]);
        // A usual cycle a day later keeps the results of the runs on its own list only.
        hub.now += 2 * DAY;
        hub.read();
        hub.read();
        assert!(!hub.state.seen.contains_key(&50) && hub.state.seen.contains_key(&100));
        // Both runs are off the list of 100, and end while nothing is read.
        hub.now += 10 * DAY;
        hub.ended(111, -10 * DAY, "success", &[("e2e", "success")]);
        hub.again(1, 2);
        hub.end(1, "success", GOOD);
        hub.end(2, "failure", &[("nightly", "failure")]);
        let part = hub.read_part(3);
        assert!(!part.complete);
        assert_eq!(hub.asked[2], Request::Run { id: 1 });
        // The next cycle goes on with the one that is left.
        hub.read_part(3);
        assert_eq!(hub.asked[2], Request::Run { id: 2 });
        hub.read();
        assert_eq!(hub.broken(), ["nightly"]);
        // What had ended before the gap is not taken as new.
        assert!(!hub.state.unread.iter().any(|u| u.run.id < 111));
        assert!(!hub.state.seen.contains_key(&50));
    }

    #[test]
    fn a_run_that_left_both_lists_is_read_by_its_id() {
        let mut hub = Hub::new();
        hub.ended(1, 9 * DAY, "failure", LINT);
        hub.read();
        for id in 2..=40 {
            hub.ended(id, 60 - id as i64, "success", &[("e2e", "success")]);
        }
        hub.again(1, 2);
        assert_eq!(hub.read(), [Value::Null; 0], "it was told");
        assert!(
            hub.state.live[&1].running,
            "seen in the list of running ones"
        );
        hub.end(1, "success", GOOD);
        hub.read();
        assert!(hub.asked.contains(&Request::Run { id: 1 }));
        assert_eq!(hub.broken(), [""; 0]);
    }

    #[test]
    fn a_deleted_run_is_forgotten_and_its_job_stays_broken() {
        let mut hub = Hub::new();
        hub.ended(1, 900, "failure", LINT);
        hub.read();
        hub.ended(2, 60, "failure", GOOD);
        hub.deleted.insert(2);
        hub.run(3, 50)["status"] = json!("in_progress");
        hub.read();
        assert_eq!(hub.jobs_read(), [2]);
        assert!(hub.state.unread.is_empty());
        hub.read();
        assert_eq!(hub.jobs_read(), [0; 0], "the list still has it");
        hub.runs.remove(&3);
        hub.runs.remove(&1);
        hub.look = true;
        hub.read();
        assert!(hub.state.live.is_empty());
        assert!(hub.asked.contains(&Request::Look { id: 1 }));
        assert_eq!(hub.broken(), ["lint"]);
    }

    #[test]
    fn an_older_run_that_ends_later_counts_for_what_the_newer_one_did_not_run() {
        let mut hub = Hub::new();
        hub.run(1, 900)["status"] = json!("in_progress");
        hub.ended(
            2,
            800,
            "success",
            &[("lint", "success"), ("e2e", "skipped")],
        );
        assert_eq!(hub.read(), [Value::Null; 0]);
        hub.end(1, "failure", &[("lint", "failure"), ("e2e", "failure")]);
        let events = hub.read();
        assert_eq!(jobs_of(&events[0]), ["+e2e"]);
        assert_eq!(events[0]["run"]["number"], 1);
    }

    #[test]
    fn a_first_attempt_is_read_while_the_second_one_runs() {
        let mut hub = Hub::new();
        hub.ended(1, 900, "failure", LINT);
        let part = hub.read_part(2);
        assert_eq!(
            hub.state.clone().tell(&part, READER),
            [],
            "its jobs are not read"
        );
        hub.again(1, 2);
        let events = hub.read();
        assert_eq!(jobs_of(&events[0]), ["+lint"]);
        let first = |r: &Request| {
            matches!(
                r,
                Request::Jobs {
                    run: 1,
                    attempt: 1,
                    ..
                }
            )
        };
        assert!(hub.asked.iter().any(first));
        hub.end(1, "success", GOOD);
        hub.read();
        assert_eq!(hub.broken(), [""; 0]);
    }

    #[test]
    fn a_look_reads_the_old_run_that_was_not_looked_at_for_longest() {
        let mut hub = Hub::new();
        hub.ended(1, 9 * DAY, "failure", LINT);
        hub.read();
        hub.run(2, 0);
        hub.ended(3, -1, "failure", &[("e2e", "failure")]);
        hub.read();
        assert_eq!(
            hub.state
                .old_runs(&hub.state.begin(hub.now, 40, false, BTreeMap::new()))
                .len(),
            3
        );
        for id in 4..=40 {
            hub.ended(id, -(id as i64), "success", &[("x", "success")]);
        }
        let look = |hub: &Hub| {
            let of = |r: &&Request| matches!(r, Request::Look { .. });
            hub.asked.iter().find(of).cloned()
        };
        hub.read();
        assert_eq!(look(&hub), None, "none is due");
        hub.look = true;
        for id in [1, 2, 3, 1] {
            hub.read();
            assert_eq!(look(&hub), Some(Request::Look { id }));
        }
        // One that waited and ended between two cycles is found by it.
        hub.end(2, "failure", &[("slow", "failure")]);
        hub.read();
        assert_eq!(hub.broken(), ["e2e", "lint", "slow"]);
    }

    #[test]
    fn nothing_is_told_before_the_lists_and_the_jobs_that_matter_are_read() {
        let mut hub = Hub::new();
        hub.ended(1, 900, "failure", LINT);
        hub.ended(2, 800, "failure", &[("e2e", "failure")]);
        hub.ended(3, 700, "success", GOOD);
        hub.ended(
            4,
            600,
            "success",
            &[("lint", "skipped"), ("e2e", "skipped")],
        );
        for most in 1..6 {
            let mut hub = Hub {
                runs: hub.runs.clone(),
                jobs: hub.jobs.clone(),
                ..Hub::new()
            };
            let part = hub.read_part(most);
            assert_eq!(hub.state.tell(&part, READER), [], "after {most}");
        }
        assert_eq!(hub.read(), [Value::Null; 0]);
        assert_eq!(
            hub.jobs_read(),
            [2, 1, 4, 3],
            "failed first, the newest first"
        );
        let urgent = |r: &Request| matches!(r, Request::Jobs { urgent: true, .. });
        assert!(hub.asked[2..6].iter().all(urgent), "{:?}", hub.asked);
        // Nothing is broken: the jobs of the next one can wait.
        hub.ended(5, 0, "success", GOOD);
        hub.read();
        assert_eq!(hub.asked[2].share(), Share::Spare);
    }

    #[test]
    fn another_workflow_has_its_own_event() {
        let mut hub = Hub::new();
        hub.ended(1, 900, "failure", LINT);
        hub.ended(2, 900, "failure", LINT);
        hub.set(2, "workflow_id", json!(8));
        hub.set(2, "name", json!("Docs"));
        let names: Vec<Value> = hub.read().iter().map(|e| e["workflow"].clone()).collect();
        assert_eq!(names, ["CI", "Docs"]);
    }

    #[test]
    fn a_workflow_whose_runs_have_titles_of_their_own_is_named_by_itself() {
        // `run-name` puts the title of the run where the name of the workflow is otherwise.
        let titled = |hub: &mut Hub, id: u64, title: &str| {
            hub.set(id, "name", json!(title));
            hub.set(id, "display_title", json!(title));
            hub.set(id, "path", json!(".github/workflows/deploy.yml"));
        };
        let mut hub = Hub::new();
        hub.ended(1, 900, "failure", LINT);
        titled(&mut hub, 1, "Deploy 1 by ann");
        // GitHub may put the ref of the file behind it.
        let path = ".github/workflows/deploy.yml@refs/heads/main";
        hub.set(1, "path", json!(path));
        assert_eq!(hub.read()[0]["workflow"], "deploy.yml");
        hub.ended(2, 0, "success", GOOD);
        titled(&mut hub, 2, "Deploy 2 by bob");
        assert_eq!(hub.read()[0]["workflow"], "deploy.yml");
        // The title of a push is that of its commit; the title of a scheduled run is the name.
        let mut hub = Hub::new();
        hub.ended(1, 900, "failure", LINT);
        hub.set(1, "display_title", json!("fix: it"));
        hub.ended(2, 800, "failure", LINT);
        hub.set(2, "event", json!("schedule"));
        titled(&mut hub, 2, "CI");
        assert_eq!(hub.read()[0]["workflow"], "CI");
    }

    #[test]
    fn the_same_failure_is_told_once() {
        let mut hub = Hub::new();
        let both = &[("lint", "failure"), ("e2e", "failure")];
        hub.ended(1, 900, "failure", both);
        assert_eq!(hub.read().len(), 1);
        assert_eq!(hub.read(), [Value::Null; 0], "read again");
        hub.again(1, 2);
        assert_eq!(hub.read(), [Value::Null; 0], "it runs again");
        hub.end(1, "failure", LINT);
        assert_eq!(hub.read(), [Value::Null; 0], "it failed again, in fewer");
        hub.again(1, 3);
        hub.end(1, "failure", both);
        assert_eq!(hub.read(), [Value::Null; 0], "and in the same ones");
        for (id, jobs) in [(2, &both[..]), (3, LINT)] {
            hub.ended(id, -(id as i64), "failure", jobs);
            assert_eq!(hub.read(), [Value::Null; 0], "the newer run {id}");
        }
    }

    #[test]
    fn a_job_that_newly_breaks_is_told_with_the_known_ones_after_it() {
        let mut hub = Hub::new();
        hub.ended(1, 900, "failure", &[("a", "failure"), ("z", "success")]);
        assert_eq!(jobs_of(&hub.read()[0]), ["+a"]);
        hub.ended(2, 0, "failure", &[("a", "skipped"), ("z", "failure")]);
        hub.ended(3, -1, "failure", &[("a", "failure"), ("z", "skipped")]);
        let events = hub.read();
        assert_eq!(events.len(), 1);
        assert_eq!(jobs_of(&events[0]), ["+z", "a"]);
        assert_eq!(events[0]["already_failing"], true);
        assert_eq!(
            events[0]["run"]["number"], 2,
            "the newest that broke a new one"
        );
        assert_eq!(events[0]["commit"], "sha2");
        assert_eq!(hub.read(), [Value::Null; 0]);
        // The job without a name is one like the others.
        for (id, how, jobs, told, says) in [
            (4, "startup_failure", &[][..], "+- a z", "that is new"),
            (
                5,
                "failure",
                &[("y", "failure")],
                "+y - a z",
                "told of that before",
            ),
        ] {
            hub.ended(id, -(id as i64), how, jobs);
            let events = hub.read();
            assert_eq!(jobs_of(&events[0]).join(" "), told);
            let meaning = events[0]["meaning"].as_str().unwrap();
            assert!(meaning.contains(says), "{meaning}");
        }
    }

    #[test]
    fn a_told_job_that_fails_again_before_the_recovery_is_not_told() {
        let mut hub = Hub::new();
        hub.ended(1, 900, "failure", &[("a", "failure"), ("b", "failure")]);
        assert_eq!(hub.read().len(), 1);
        for (id, a, b) in [(2, "success", "failure"), (3, "failure", "success")] {
            hub.ended(id, -(id as i64), "failure", &[("a", a), ("b", b)]);
            assert_eq!(hub.read(), [Value::Null; 0], "run {id}");
        }
        assert_eq!(hub.broken(), ["a"]);
    }

    #[test]
    fn failed_runs_between_two_reads_give_one_event() {
        let mut hub = Hub::new();
        hub.ended(1, 900, "failure", &[("a", "failure")]);
        hub.ended(2, 800, "failure", &[("b", "failure")]);
        hub.ended(3, 700, "failure", &[("b", "failure")]);
        let events = hub.read();
        assert_eq!(events.len(), 1);
        assert_eq!(jobs_of(&events[0]), ["+a", "+b"]);
        assert_eq!(events[0]["run"]["number"], 3);
    }

    #[test]
    fn what_one_coordinator_was_told_does_not_count_for_another() {
        let mut hub = Hub::new();
        let second = Reader {
            coordinator: "c2",
            ..READER
        };
        hub.ended(1, 900, "failure", LINT);
        assert_eq!(hub.read().len(), 1);
        let cycle = hub.read_part(999);
        assert_eq!(hub.state.tell(&cycle, READER), []);
        let events = hub.state.tell(&cycle, second);
        assert_eq!(events.len(), 1);
        let body: Value = serde_json::from_str(&events[0].body).unwrap();
        assert_eq!(jobs_of(&body), ["+lint"]);
        assert_eq!(body["already_failing"], false);
        assert_eq!(hub.state.tell(&cycle, second), []);
    }

    #[test]
    fn results_that_no_event_needs_are_dropped_after_thirty_days() {
        let mut hub = Hub::new();
        hub.ended(
            1,
            900,
            "failure",
            &[("a", "failure"), ("b", "failure"), ("c", "success")],
        );
        hub.read();
        hub.ended(2, -10, "success", &[("a", "skipped"), ("b", "success")]);
        hub.read();
        let known = |hub: &Hub| -> Vec<String> {
            let jobs = &hub.state.workflows[&CI].jobs;
            jobs.keys().filter(|n| !n.is_empty()).cloned().collect()
        };
        hub.now += 29 * DAY;
        hub.read();
        assert_eq!(known(&hub), ["a", "b", "c"]);
        hub.now += 2 * DAY;
        hub.read();
        assert_eq!(known(&hub), ["a", "b"], "one is broken, one was told");
        let cycle = hub.read_part(999);
        hub.state.prune(&cycle, &["c2".to_owned()].into());
        assert_eq!(
            hub.state.told,
            BTreeMap::new(),
            "the coordinator is no more"
        );
        assert_eq!(known(&hub), ["a"]);
    }

    /// The type of each event and the number of its run.
    fn types(events: &[Value]) -> Vec<String> {
        let of = |e: &Value| format!("{} {}", e["type"].as_str().unwrap(), e["run"]["number"]);
        events.iter().map(of).collect()
    }

    #[test]
    fn a_newer_run_that_passes_ends_the_failure() {
        let mut hub = Hub::new();
        hub.ended(1, 900, "failure", LINT);
        hub.read();
        hub.ended(2, 0, "success", GOOD);
        let cycle = hub.read_part(999);
        let events = hub.state.clone().tell(&cycle, READER);
        assert_eq!(events[0].event_type, "main_ci_recovered");
        assert_eq!(events[0].subject, "main_ci_recovered repo CI #2");
        let events = hub.read();
        assert_eq!(events.len(), 1);
        let meaning = events[0]["meaning"].as_str().unwrap();
        for part in ["No job", "default branch", "starts nothing by itself"] {
            assert!(meaning.contains(part), "{meaning}");
        }
        let body = json!({"type": "main_ci_recovered", "project": READER.project,
            "repository": "repo", "workflow": "CI", "branch": "main",
            "run": {"number": 2, "url": "https://github.com/octo/repo/actions/runs/2"},
            "commit": "sha2", "meaning": meaning});
        assert_eq!(events[0], body);
        assert_eq!(hub.read(), [Value::Null; 0], "once");
        // From here on it is told as if nothing had been.
        hub.ended(3, -50, "failure", LINT);
        let events = hub.read();
        assert_eq!(jobs_of(&events[0]), ["+lint"]);
        assert_eq!(events[0]["already_failing"], false);
    }

    #[test]
    fn the_failed_run_that_passes_when_started_again_ends_the_failure() {
        let mut hub = Hub::new();
        hub.run(1, 950)["status"] = json!("in_progress");
        hub.ended(2, 900, "failure", LINT);
        assert_eq!(types(&hub.read()), ["main_ci_failed 2"]);
        hub.again(2, 2);
        hub.end(1, "success", GOOD);
        assert_eq!(
            hub.read(),
            [Value::Null; 0],
            "an older one says nothing of it"
        );
        hub.end(2, "success", GOOD);
        assert_eq!(types(&hub.read()), ["main_ci_recovered 2"]);
    }

    #[test]
    fn what_does_not_pass_the_broken_job_ends_nothing() {
        let mut hub = Hub::new();
        hub.ended(1, 900, "failure", LINT);
        hub.read();
        hub.ended(2, 0, "success", GOOD);
        hub.set(2, "workflow_id", json!(8));
        assert_eq!(hub.read(), [Value::Null; 0], "another workflow");
        hub.run(3, -10);
        assert_eq!(hub.read(), [Value::Null; 0], "it waits");
        hub.set(3, "status", json!("in_progress"));
        assert_eq!(hub.read(), [Value::Null; 0], "it runs");
        let cut_off = &[("lint", "success"), ("e2e", "cancelled")];
        hub.end(3, "cancelled", cut_off);
        assert_eq!(hub.read(), [Value::Null; 0], "it was cancelled");
        let skips = &[("lint", "skipped"), ("e2e", "success")];
        hub.ended(4, -20, "success", skips);
        assert_eq!(hub.read(), [Value::Null; 0], "it skipped the job");
        hub.ended(5, -30, "success", GOOD);
        hub.ended(6, -40, "success", GOOD);
        assert_eq!(
            types(&hub.read()),
            ["main_ci_recovered 6"],
            "the newer of two"
        );
    }

    #[test]
    fn all_broken_jobs_have_to_pass_in_whatever_run() {
        let mut hub = Hub::new();
        hub.ended(1, 900, "startup_failure", &[]);
        assert_eq!(hub.read().len(), 1);
        hub.ended(2, 0, "failure", LINT);
        assert_eq!(jobs_of(&hub.read()[0]), ["+lint", "-"]);
        hub.ended(3, -10, "failure", &[("lint", "success"), ("x", "failure")]);
        hub.ended(4, -20, "success", &[("x", "skipped")]);
        assert_eq!(jobs_of(&hub.read()[0]), ["+x"], "the nameless one passed");
        hub.again(3, 2);
        hub.end(3, "success", &[("lint", "success"), ("x", "success")]);
        // Run 4 is newer, and the job without a name passed in it.
        assert_eq!(types(&hub.read()), ["main_ci_recovered 4"]);
    }

    #[test]
    fn a_failure_that_was_not_told_has_no_end_to_tell() {
        let mut hub = Hub::new();
        hub.ended(1, 900, "failure", LINT);
        hub.ended(2, 800, "success", GOOD);
        assert_eq!(hub.read(), [Value::Null; 0]);
        hub.ended(3, 0, "failure", LINT);
        assert_eq!(hub.read().len(), 1);
        hub.ended(4, -10, "success", GOOD);
        let cycle = hub.read_part(999);
        let second = Reader {
            coordinator: "c2",
            ..READER
        };
        assert_eq!(hub.state.tell(&cycle, second), []);
        assert_eq!(hub.state.tell(&cycle, READER).len(), 1);
    }

    #[test]
    fn an_event_names_twenty_jobs_and_stays_below_the_limit() {
        let mut hub = Hub::new();
        let name = |n: usize| format!("{n:02}{}", "\"ł\\\u{1}".repeat(100));
        hub.run(1, 900)["name"] = json!("\"".repeat(900));
        hub.end(1, "failure", &[]);
        let jobs = (0..130).map(|n| (name(n), "failure")).collect();
        hub.jobs.insert((1, 1), jobs);
        let cycle = hub.read_part(999);
        let events = hub.state.tell(&cycle, READER);
        assert!(
            events[0].body.len() <= MAX_BODY_BYTES,
            "{}",
            events[0].body.len()
        );
        assert!(events[0].subject.ends_with(" #1") && events[0].subject.len() <= 200);
        let body: Value = serde_json::from_str(&events[0].body).unwrap();
        assert_eq!(body["failed_jobs"].as_array().unwrap().len(), 20);
        assert_eq!(body["more_failed_jobs"], 110);
        let first = body["failed_jobs"][0]["name"].as_str().unwrap();
        assert!(
            first.starts_with("00\"ł\\ \"ł") && first.len() <= 200,
            "{first}"
        );
        assert_eq!(hub.jobs_read(), [1, 1], "two pages");
    }

    #[test]
    fn an_answer_of_another_form_is_unreadable() {
        let mut state = RepoState::new("main", NOW);
        let mut cycle = state.begin(NOW, 40, false, BTreeMap::new());
        let request = state.next(&mut cycle).unwrap();
        for body in [json!({}), json!({"workflow_runs": [{"id": 1}]})] {
            let answer = Answer::Found(body);
            assert_eq!(state.take(&mut cycle, &request, &answer), Err(Unreadable));
        }
        assert_eq!(state, RepoState::new("main", NOW));
    }
}
