//! The watching of CI on the default branch of each repository that a running coordinator has
//! selected (#2905, specs/2905-main-ci-event): who watches what, one read of a repository within its
//! request budget, and the loop. What the answers mean is in [`micold_core::coordination::main_ci`].

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Weak};
use std::time::Duration;

use micold_core::access::scoped_credential::SecretToken;
use micold_core::coordination::coordinator::CoordinatorRecord;
use micold_core::coordination::main_ci::{
    Answer, Cycle, Reader, RepoState, Request, Share, FAILED_EVENT, RECOVERED_EVENT,
};
use micold_core::coordination::message::{MessageStore, NewMessage, StoredMessage};
use micold_core::coordination::pr_monitor::CiReason;
use micold_core::coordination::wake::CoordinatorEvent;
use micold_core::fleet::store::{CoordinatorStore as _, StoreError, UnitStore};
use micold_core::platform::process::RunOutcome;
use micold_core::platform::protocol::messages::CoordinatorCallError;
use micold_core::review::pull_request::split_response;
use micold_core::trackers::github::GhRunner;
use serde::{Deserialize, Serialize};

use super::main_ci_store::SqlMainCiStore;
use super::messages::{event, new_id, pointer_again, MessageEnv, Pointer};
use super::pr_watch::{internal, project_repos, reason_of, source_in, Source};
use super::queue::running_coordinators;
use crate::coordination::service::CoordinationService;
use crate::workspaces::projects_store::ProjectRow;

/// The seconds from one read of a repository to the next.
const EVERY: i64 = 40;
/// The seconds from one read of the default branch's name to the next.
const BRANCH_EVERY: i64 = 5 * 60;
/// The requests in [`HOUR`] that are not sent at a fixed distance.
const OTHER: usize = 55;
/// How many of them are sent when nothing waits for the answer.
const SPARE: usize = 35;
const HOUR: i64 = 60 * 60;
/// How long GitHub has for one answer.
const TIMEOUT: Duration = Duration::from_secs(30);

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

/// Whether what last happened at `last` is due at `now`. A `last` after `now` is of a clock that was
/// set back, and holds nothing up.
fn due(last: i64, every: i64, now: i64) -> bool {
    last > now || now - last >= every
}

impl Budget {
    /// Counts a request of `share` that is about to be sent at `now`; false when there is none left.
    fn take(&mut self, share: Share, now: i64) -> bool {
        self.other.retain(|at| *at <= now && now - at < HOUR);
        let most = match share {
            // The cycle counted it.
            Share::Cycle => return true,
            Share::Look => {
                self.look = now;
                return true;
            }
            Share::Other => OTHER,
            Share::Spare => SPARE,
        };
        let left = self.other.len() < most;
        if left {
            self.other.push(now);
        }
        left
    }
}

/// One project through which a repository is watched.
#[derive(Clone)]
pub struct Way {
    /// The identity of the project.
    pub project: String,
    /// The repository's label in it.
    pub label: String,
    /// The project's token for it.
    pub token: Option<SecretToken>,
    /// The running coordinators that have the project selected.
    pub coordinators: BTreeSet<String>,
}

/// A repository on GitHub that a running coordinator has selected.
#[derive(Clone)]
pub struct Watched {
    /// `owner/name`, lower case.
    pub repo: String,
    /// The projects that have it, by identity and label.
    pub ways: Vec<Way>,
}

/// What `running`, the ids of the coordinators that run, watch (plan.md, *Who watches what*).
/// `source_of` resolves the repository and token of a project's repository.
pub fn watched(
    running: &BTreeSet<String>,
    records: &[CoordinatorRecord],
    rows: &[ProjectRow],
    source_of: &dyn Fn(&str, &str) -> Source,
) -> Vec<Watched> {
    let mut selected: BTreeMap<(String, String), BTreeSet<String>> = BTreeMap::new();
    for record in records {
        let id = record.id.as_str();
        if !running.contains(id) {
            continue;
        }
        for project in &record.projects {
            let Some(repos) = project_repos(rows, project) else {
                continue;
            };
            for label in repos.labels {
                let of = selected.entry((repos.identity.clone(), label)).or_default();
                of.insert(id.to_owned());
            }
        }
    }
    let mut all: BTreeMap<String, Vec<Way>> = BTreeMap::new();
    for ((project, label), coordinators) in selected {
        let Source { repo, token } = source_of(&project, &label);
        let Some(repo) = repo else {
            continue;
        };
        let name = format!("{}/{}", repo.owner(), repo.name()).to_lowercase();
        all.entry(name).or_default().push(Way {
            project,
            label,
            token,
            coordinators,
        });
    }
    let watched = all.into_iter().map(|(repo, ways)| Watched { repo, ways });
    watched.collect()
}

/// What this process knows of one repository beside the store.
#[derive(Debug, Default)]
pub struct Memory {
    /// When the next cycle is due.
    due: i64,
    /// When each run was last read by its id.
    looked: BTreeMap<u64, i64>,
    /// Why it could not be read through each project, as logged last.
    reasons: BTreeMap<String, CiReason>,
    /// The failure of the store, as logged last.
    store_failure: Option<String>,
    /// The coordinators of whose events none lacks its pointer. One that is not here may have an
    /// event that was stored right before the process stopped.
    pointed: BTreeSet<String>,
}

impl Memory {
    /// Notes that `repo` cannot be read through `ways`, and logs a reason that is new.
    fn unread(&mut self, repo: &str, ways: &[&Way], reason: CiReason) {
        for way in ways {
            if self.reasons.insert(way.project.clone(), reason) != Some(reason) {
                tracing::warn!(
                    repository = repo,
                    project = %way.project,
                    reason = reason.as_str(),
                    "CI on the default branch: GitHub gives no answer that can be used"
                );
            }
        }
    }

    /// Logs a failure of the store that is new.
    fn store_failed(&mut self, repo: &str, error: &StoreError) {
        let text = error.to_string();
        if self.store_failure.as_ref() != Some(&text) {
            tracing::warn!(repository = repo, %error, "CI on the default branch: the store failed");
            self.store_failure = Some(text);
        }
    }
}

/// What a cycle runs over.
pub struct CiEnv<'a> {
    /// What is known of the repositories.
    pub store: &'a SqlMainCiStore,
    /// Where the events go.
    pub messages: &'a dyn MessageStore,
    /// The units, for the pointers.
    pub units: &'a dyn UnitStore,
    /// The ids of all coordinators, also of those that do not run.
    pub coordinators: &'a BTreeSet<String>,
    /// When the round began, Unix seconds.
    pub now: i64,
    /// The time, for the requests of a long cycle.
    pub clock: &'a dyn Fn() -> i64,
    /// The seconds between two cycles.
    pub every: i64,
}

/// Why a cycle ends before all is read.
enum Stop {
    /// GitHub gave no usable answer.
    Unread(CiReason),
    /// The store failed.
    Store(StoreError),
}

impl From<StoreError> for Stop {
    fn from(error: StoreError) -> Self {
        Self::Store(error)
    }
}

/// The answer to `GET path` through `runner`. `may_be_missing`: "not found" is an answer.
fn ask(runner: &dyn GhRunner, path: &str, may_be_missing: bool) -> Result<Answer, CiReason> {
    let args = ["api", "--hostname", "github.com", "--include", path];
    let outcome = runner.run(args.map(str::to_owned).to_vec(), TIMEOUT);
    let reason = reason_of(&outcome);
    let RunOutcome::Exited { stdout, .. } = &outcome else {
        return Err(reason);
    };
    let Some(response) = split_response(stdout) else {
        return Err(reason);
    };
    match response.status {
        404 if may_be_missing && reason != CiReason::RateLimited => Ok(Answer::Missing),
        200 => serde_json::from_slice(response.body)
            .map(Answer::Found)
            .map_err(|_| reason),
        _ => Err(reason),
    }
}

/// One cycle of one repository.
struct Read<'a> {
    env: &'a CiEnv<'a>,
    repo: &'a str,
    /// What is known; its branch is empty before the default branch was read.
    state: RepoState,
    budget: Budget,
    /// The default branch is to be read.
    branch_due: bool,
    /// The first list, once it was answered.
    first: Option<Request>,
}

impl Read<'_> {
    /// Reads all that is needed, as far as the budget goes, with one token.
    fn serve(&mut self, runner: &dyn GhRunner, memory: &mut Memory) -> Result<Cycle, Stop> {
        if self.branch_due {
            self.read_branch(runner, memory)?;
        }
        let look = due(self.budget.look, 2 * self.env.every, self.env.now);
        let looked = std::mem::take(&mut memory.looked);
        let mut cycle = self.state.begin(self.env.now, self.env.every, look, looked);
        let end = self.read_runs(runner, &mut cycle);
        memory.looked = cycle.clone().looked();
        end.map(|()| cycle)
    }

    fn read_branch(&mut self, runner: &dyn GhRunner, memory: &mut Memory) -> Result<(), Stop> {
        self.budget.branch = (self.env.clock)();
        self.env
            .store
            .save_requests(self.repo, &self.budget, None)?;
        let answer = ask(runner, &format!("repos/{}", self.repo), false).map_err(Stop::Unread)?;
        let branch = match &answer {
            Answer::Found(body) => body["default_branch"].as_str().unwrap_or_default(),
            Answer::Missing => "",
        };
        if branch.is_empty() {
            return Err(Stop::Unread(CiReason::Unavailable));
        }
        self.branch_due = false;
        if self.state.branch != branch {
            self.state = RepoState::new(branch, self.env.now);
            memory.looked.clear();
        }
        Ok(())
    }

    fn read_runs(&mut self, runner: &dyn GhRunner, cycle: &mut Cycle) -> Result<(), Stop> {
        while let Some(request) = self.state.next(cycle) {
            let share = request.share();
            if !self.budget.take(share, (self.env.clock)()) {
                // What comes after it needs a request of the same kind or can wait longer.
                break;
            }
            if share != Share::Cycle {
                let learned = (share != Share::Look).then_some(&self.state);
                self.env
                    .store
                    .save_requests(self.repo, &self.budget, learned)?;
            }
            let path = request.path(self.repo, &self.state.branch);
            let answer = ask(runner, &path, request.may_be_missing()).map_err(Stop::Unread)?;
            self.state
                .take(cycle, &request, &answer)
                .map_err(|_| Stop::Unread(CiReason::Unavailable))?;
            self.first.get_or_insert(request);
        }
        Ok(())
    }

    /// Whether another token lists the runs too.
    fn prove(&self, runner: &dyn GhRunner, first: &Request) -> Result<(), Stop> {
        let path = first.path(self.repo, &self.state.branch);
        match ask(runner, &path, false).map_err(Stop::Unread)? {
            Answer::Found(body) if body["workflow_runs"].is_array() => Ok(()),
            _ => Err(Stop::Unread(CiReason::Unavailable)),
        }
    }

    /// The events for the coordinators of `ways`, which count as told then.
    fn tell(&mut self, cycle: &Cycle, ways: &[&Way]) -> Vec<NewMessage> {
        let mut done = BTreeSet::new();
        let mut new = Vec::new();
        for way in ways {
            for coordinator in &way.coordinators {
                if !done.insert(coordinator) {
                    continue;
                }
                let reader = Reader {
                    coordinator,
                    project: &way.project,
                    repository: &way.label,
                };
                new.extend(self.state.tell(cycle, reader).into_iter().map(|e| {
                    let id = new_id();
                    let kind = if e.event_type == FAILED_EVENT {
                        CoordinatorEvent::MainCiFailed
                    } else {
                        CoordinatorEvent::MainCiRecovered
                    };
                    event(coordinator, None, &id, kind, &e.subject, &e.body)
                }));
            }
        }
        self.state.prune(cycle, self.env.coordinators);
        new
    }
}

/// Reads the repository `of` once and tells its coordinators, when a cycle is due (plan.md, *One
/// cycle*). `runner_of` makes the runner for a token. The pointers to type, and whether an event was
/// stored. **Blocking.**
pub fn cycle_once(
    env: &CiEnv<'_>,
    of: &Watched,
    memory: &mut Memory,
    runner_of: &dyn Fn(SecretToken) -> Box<dyn GhRunner>,
) -> (Vec<Pointer>, bool) {
    memory.due = env.now + env.every;
    let stored = cycle(env, of, memory, runner_of).unwrap_or_else(|error| {
        memory.store_failed(&of.repo, &error);
        Vec::new()
    });
    for new in &stored {
        memory.pointed.remove(&new.message.coordinator);
    }
    (point(env, of, memory), !stored.is_empty())
}

/// The pointers for the events of this feature that lack one, also those of an earlier process
/// (FR-007, FR-011). Who could not be looked at now is looked at in the next cycle.
fn point(env: &CiEnv<'_>, of: &Watched, memory: &mut Memory) -> Vec<Pointer> {
    let messages = MessageEnv {
        messages: env.messages,
        units: env.units,
        now: env.now,
    };
    let ours = |kind: Option<&str>| matches!(kind, Some(FAILED_EVENT | RECOVERED_EVENT));
    let mut pointers = Vec::new();
    for coordinator in of.ways.iter().flat_map(|way| &way.coordinators) {
        if memory.pointed.contains(coordinator) {
            continue;
        }
        let Ok(all) = env.messages.list(coordinator).map_err(internal) else {
            continue;
        };
        // One pointer tells of all that wait: the first one made ends the search.
        let made = all
            .iter()
            .filter(|(m, _)| ours(m.message.event_type.as_deref()))
            .find_map(|event| pointer_again(&messages, event).transpose());
        match made {
            Some(Err(_)) => continue,
            Some(Ok(pointer)) => pointers.push(pointer),
            None => {}
        }
        memory.pointed.insert(coordinator.clone());
    }
    pointers
}

/// [`cycle_once`] up to the stored events.
fn cycle(
    env: &CiEnv<'_>,
    of: &Watched,
    memory: &mut Memory,
    runner_of: &dyn Fn(SecretToken) -> Box<dyn GhRunner>,
) -> Result<Vec<StoredMessage>, StoreError> {
    let (state, budget) = env.store.load(&of.repo)?;
    if !due(budget.cycle, env.every, env.now) {
        memory.due = budget.cycle + env.every;
        return Ok(Vec::new());
    }
    // By the token's value: a token that two projects share is one for GitHub.
    let mut tokens: Vec<(&SecretToken, Vec<&Way>)> = Vec::new();
    for way in &of.ways {
        let Some(token) = &way.token else {
            memory.unread(&of.repo, &[way], CiReason::NoToken);
            continue;
        };
        match tokens.iter_mut().find(|(known, _)| *known == token) {
            Some((_, ways)) => ways.push(way),
            None => tokens.push((token, vec![way])),
        }
    }
    if tokens.is_empty() {
        return Ok(Vec::new());
    }
    let mut read = Read {
        env,
        repo: &of.repo,
        branch_due: state.is_none() || due(budget.branch, BRANCH_EVERY, env.now),
        state: state.unwrap_or_else(|| RepoState::new("", env.now)),
        budget: Budget {
            cycle: env.now,
            ..budget
        },
        first: None,
    };
    env.store.save_requests(&of.repo, &read.budget, None)?;
    let mut served = None;
    let mut readable: Vec<&Way> = Vec::new();
    for (token, ways) in tokens {
        let runner = runner_of(token.clone());
        let end = match read.first.clone() {
            None => read
                .serve(&*runner, memory)
                .map(|cycle| served = Some(cycle)),
            Some(first) => read.prove(&*runner, &first),
        };
        match end {
            Ok(()) => {
                for way in &ways {
                    memory.reasons.remove(&way.project);
                }
                readable.extend(ways);
            }
            Err(Stop::Unread(reason)) => memory.unread(&of.repo, &ways, reason),
            Err(Stop::Store(error)) => return Err(error),
        }
        if read.first.is_some() && served.is_none() {
            // It broke off, so nobody is told anything in this cycle.
            break;
        }
    }
    if read.state.branch.is_empty() {
        return Ok(Vec::new());
    }
    readable.sort_by_key(|way| (&way.project, &way.label));
    let new = served.map_or_else(Vec::new, |cycle| read.tell(&cycle, &readable));
    let stored = env.store.save(&of.repo, &read.state, &new, env.now)?;
    memory.store_failure = None;
    Ok(stored.unwrap_or_else(|| {
        tracing::warn!(
            repository = of.repo,
            "CI on the default branch: an event has the id of another message; told again"
        );
        Vec::new()
    }))
}

/// The seconds between two cycles: those of the PR poller where a test sets them, else [`EVERY`].
fn every() -> i64 {
    let set = std::env::var_os(super::pr_watch::POLL_ENV).is_some();
    let secs = set.then(|| super::pr_watch::poll_interval().as_secs());
    secs.and_then(|secs| i64::try_from(secs).ok())
        .unwrap_or(EVERY)
}

/// What is watched now, and the ids of all coordinators. **Blocking.**
fn watched_now(
    coordination: &CoordinationService,
) -> Result<(Vec<Watched>, BTreeSet<String>), CoordinatorCallError> {
    let running = running_coordinators(coordination)?.into_iter().collect();
    let records = coordination.coordinators.list().map_err(internal)?;
    let all = records.iter().map(|r| r.id.as_str().to_owned()).collect();
    let rows = coordination.projects().rows.list().map_err(internal)?;
    let source_of = |project: &str, label: &str| source_in(coordination, &rows, project, label);
    Ok((watched(&running, &records, &rows, &source_of), all))
}

/// One cycle of `of` over the orchestrator's stores, whose pointers are typed. **Blocking.**
fn read_and_deliver(
    coordination: &CoordinationService,
    of: &Watched,
    memory: &mut Memory,
    (coordinators, now): (&BTreeSet<String>, i64),
    (directory, handle): (&dyn super::daemons::SendPrompt, &tokio::runtime::Handle),
) {
    let env = CiEnv {
        store: &coordination.main_ci,
        messages: &*coordination.messages,
        units: &*coordination.units,
        coordinators,
        now,
        clock: &|| coordination.now(),
        every: every(),
    };
    let base = coordination.github_api();
    let runner_of = |token| -> Box<dyn GhRunner> {
        Box::new(micold_daemon::trackers::github_http::HttpGh::new(
            &base, token,
        ))
    };
    let (pointers, stored) = cycle_once(&env, of, memory, &runner_of);
    if stored {
        coordination.messages_changed();
    }
    super::coordinator_calls::deliver_or_park(coordination, directory, handle, &pointers);
}

/// Watches CI on the default branches (FR-001): each repository on its own, so that a slow one
/// delays no other, and never one of them twice at a time.
pub(crate) fn watch(
    shared: Weak<crate::platform::runtime::Shared>,
    coordination: Arc<CoordinationService>,
) {
    tokio::spawn(async move {
        let mut waiting: BTreeMap<String, Memory> = BTreeMap::new();
        let mut reading: BTreeMap<String, tokio::task::JoinHandle<Memory>> = BTreeMap::new();
        let mut listed = 0;
        loop {
            tokio::time::sleep(Duration::from_secs(1)).await;
            let Some(strong) = shared.upgrade() else {
                return;
            };
            let ended = reading.iter().filter(|(_, task)| task.is_finished());
            let ended: Vec<String> = ended.map(|(repo, _)| repo.clone()).collect();
            for repo in ended {
                if let Some(task) = reading.remove(&repo) {
                    waiting.insert(repo, task.await.unwrap_or_default());
                }
            }
            let now = coordination.now();
            // One that is due and was not read when the repositories were last listed waits for the
            // next list: a store that fails is not asked each second.
            let is_due = |memory: &Memory| memory.due <= now && memory.due > listed;
            if due(listed, every(), now) || waiting.values().any(is_due) {
                listed = now;
                let services = strong.services().cloned();
                let directory: Arc<dyn super::daemons::SendPrompt> = Arc::new(
                    crate::fleet::directory::InProcess::new(strong).with_services(services),
                );
                let store = Arc::clone(&coordination);
                let round = tokio::task::spawn_blocking(move || watched_now(&store)).await;
                // One that fails is logged where it fails, and what is known stays.
                let (watched, coordinators) = match round {
                    Ok(Ok(round)) => round,
                    _ => continue,
                };
                let coordinators = Arc::new(coordinators);
                let mut before = std::mem::take(&mut waiting);
                for of in watched {
                    if reading.contains_key(&of.repo) {
                        continue;
                    }
                    let mut memory = before.remove(&of.repo).unwrap_or_default();
                    // One that is further away than a cycle is of a clock that was set back.
                    if memory.due > now && memory.due - now <= every() {
                        waiting.insert(of.repo, memory);
                        continue;
                    }
                    let (store, directory) = (Arc::clone(&coordination), Arc::clone(&directory));
                    let (all, handle) =
                        (Arc::clone(&coordinators), tokio::runtime::Handle::current());
                    let repo = of.repo.clone();
                    let task = tokio::task::spawn_blocking(move || {
                        let to = (&*directory, &handle);
                        read_and_deliver(&store, &of, &mut memory, (&all, now), to);
                        memory
                    });
                    reading.insert(repo, task);
                }
            }
        }
    });
}
