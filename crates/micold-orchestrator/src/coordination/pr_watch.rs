//! The PR monitor service and the shared poller (#2778 M6, FR-070..FR-079, research R15): the PR
//! tools, linking a `done`'s PRs, one batched GraphQL read per cycle of every open monitor with the
//! token its repository resolves, the events of each transition and the end rules. Nothing here
//! runs in an agent session or the web client (FR-072); the service runs over the stores, so the
//! rules are tested without GitHub.

use std::collections::{BTreeMap, BTreeSet};
use std::time::{Duration, Instant};

use micold_core::access::scoped_credential::SecretToken;
use micold_core::coordination::message::{MessageStore, PrRef, StatePatch};
use micold_core::coordination::pr_monitor::{
    apply, event_key, parse_read, pr_transitions, read_query, ready_to_close, CiReason, LinkedPr,
    PrEvent, PrRead, PrState, PrTarget, PRS_PER_REQUEST,
};
use micold_core::coordination::unit::{StoredUnit, UnitState};
use micold_core::fleet::store::UnitStore;
use micold_core::platform::client_api::messages::ErrorCode;
use micold_core::platform::process::RunOutcome;
use micold_core::platform::protocol::messages::{CoordinatorCallError, TaskFlowRef};
use micold_core::trackers::github::{GhRunner, GithubRepo};
use serde_json::{json, Value};

use super::board_store::AcceptedPr;
use super::daemons::{ReadSteps, StepsAnswer};
use super::messages::{store_event_about, store_worker_event, Caller, MessageEnv, Pointer};
use super::operations::judge_report::{Asked, Judgement, NoFacts, ReportFacts};
use super::operations::{get_pr, list_prs, report_done, report_pr, watch_pr};
use super::queue::QueueEnv;
use super::task_steps_store::PrKey;
use crate::coordination::pr_monitors_store::{Link, Monitor, Registered, SqlPrStore};

/// The PR tools (contracts/mcp-tools.md, *PR tools*): `report_pr` is a worker's, the rest a
/// coordinator's.
pub const PR_TOOLS: &[&str] = &["report_pr", "watch_pr", "list_prs", "get_pr"];

/// The environment variable that shortens the poll interval (tests only), in seconds.
pub const POLL_ENV: &str = "MICOLD_PR_POLL_SECS";

/// What the service runs over.
pub struct PrEnv<'a> {
    pub prs: &'a SqlPrStore,
    pub messages: &'a dyn MessageStore,
    pub units: &'a dyn UnitStore,
    pub now: i64,
    /// What a report is judged by (#3061).
    pub facts: &'a dyn ReportFacts,
}

impl crate::coordination::service::CoordinationService {
    /// A report of a task that needs steps is judged by nothing in it, so it is not accepted:
    /// [`LiveFacts`] judges one.
    pub(crate) fn pr_env(&self, now: i64) -> PrEnv<'_> {
        PrEnv {
            prs: &self.prs,
            messages: &*self.messages,
            units: &*self.units,
            now,
            facts: &NoFacts,
        }
    }
}

impl PrEnv<'_> {
    fn message_env(&self) -> MessageEnv<'_> {
        MessageEnv {
            messages: self.messages,
            units: self.units,
            now: self.now,
        }
    }
}

/// A project as the PR tools see it: its identity and its repositories' labels.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectRepos {
    /// The registry identity.
    pub identity: String,
    /// The name a unit's ref starts with (`<name> / <worktree>`).
    pub name: String,
    /// Its repositories' labels (one, the identity's label, for a project with none recorded).
    pub labels: Vec<String>,
}

/// The project of `rows` that `named` names (its identity, name or identity's label), as the PR
/// tools see it.
pub fn project_repos(
    rows: &[crate::workspaces::projects_store::ProjectRow],
    named: &str,
) -> Option<ProjectRepos> {
    rows.iter()
        .find(|r| super::coordinator_calls::names_project(&r.identity, &r.name, named))
        .map(|r| ProjectRepos {
            identity: r.identity.clone(),
            // The name `create_worktree`'s ref starts with: a project registered from a daemon's
            // clone stores none, and its identity's label stands in.
            name: super::coordinator_calls::display_name(&r.identity, &r.name),
            labels: if r.repositories.is_empty() {
                vec![micold_core::workspaces::repository::identity_label(
                    &r.identity,
                )]
            } else {
                r.repositories
                    .iter()
                    .map(|repo| repo.label.clone())
                    .collect()
            },
        })
}

pub(super) fn refusal(code: &str, message: impl Into<String>) -> CoordinatorCallError {
    CoordinatorCallError::new(code, message)
}

pub(super) fn internal(error: impl std::fmt::Display) -> CoordinatorCallError {
    tracing::warn!(%error, "PR monitor store failed");
    refusal(
        "internal",
        "the orchestrator could not read or write its PR monitors",
    )
}

fn number_arg(args: &Value) -> Result<u64, CoordinatorCallError> {
    args.get("number")
        .and_then(Value::as_u64)
        .filter(|n| *n >= 1)
        .ok_or_else(|| refusal("invalid_pr", "a pull request number is 1 or more"))
}

/// The repository label `named` (or the only one) of a project with `labels`.
pub(crate) fn repository_of(
    labels: &[String],
    named: Option<&str>,
) -> Result<String, CoordinatorCallError> {
    let has = || labels.join(", ");
    match named.filter(|n| !n.is_empty()) {
        Some(n) if labels.iter().any(|l| l == n) => Ok(n.to_owned()),
        Some(n) => Err(refusal(
            "unknown_repository",
            format!("the project has no repository {n}; it has {}", has()),
        )),
        None if labels.len() == 1 => Ok(labels[0].clone()),
        None => Err(refusal(
            "invalid_argument",
            format!("repository is required: the project has {}", has()),
        )),
    }
}

/// The repository labels a unit holds (its stored set, FR-016).
pub(crate) fn unit_labels(unit: &StoredUnit) -> Vec<String> {
    match &unit.workspace {
        Some(w) => w.repositories.clone(),
        None => vec![micold_core::workspaces::repository::identity_label(
            &unit.record.project,
        )],
    }
}

/// The ref of unit `id` as the coordinator's tools name it, `<project name> / <worktree>`; the id
/// itself for a unit no longer stored.
pub(super) fn unit_ref(
    units: &[StoredUnit],
    project_of: &dyn Fn(&str) -> Option<ProjectRepos>,
    id: &str,
) -> String {
    units
        .iter()
        .find(|u| u.record.id.as_str() == id)
        .map_or_else(
            || id.to_owned(),
            |u| {
                let name = project_of(&u.record.project)
                    .map_or_else(|| u.record.project.clone(), |p| p.name);
                format!("{name} / {}", u.record.worktree)
            },
        )
}

/// Whether each unit linked to a monitor of `monitors` is ready to close (FR-076), by unit id.
pub fn readiness(
    monitors: &[Monitor],
    links: &[Link],
    units: &[StoredUnit],
    more_to_come: &BTreeSet<String>,
) -> BTreeMap<String, bool> {
    let mut linked: BTreeMap<&str, Vec<LinkedPr>> = BTreeMap::new();
    for link in links.iter().filter(|l| !l.only_monitored) {
        if let Some(m) = monitors.iter().find(|m| m.id == link.monitor) {
            linked.entry(&link.unit).or_default().push(LinkedPr {
                repository: m.repository.clone(),
                linked: link.seq,
                state: m.record.state,
            });
        }
    }
    linked
        .into_iter()
        .map(|(unit, prs)| {
            let done = units
                .iter()
                .find(|u| u.record.id.as_str() == unit)
                .is_some_and(|u| u.record.state == UnitState::Done);
            // What merged was not all of it (#2814 FR-039).
            let ready = !more_to_come.contains(unit) && ready_to_close(done, &prs);
            (unit.to_owned(), ready)
        })
        .collect()
}

/// A monitor as `list_prs` and `get_pr` return it: no daemon (FR-071). Each linked unit by its ref
/// (`ref_of`), the one `close_unit` takes.
pub fn monitor_value(
    m: &Monitor,
    links: &[Link],
    ready: &BTreeMap<String, bool>,
    ref_of: &dyn Fn(&str) -> String,
) -> Value {
    let units: Vec<Value> = links
        .iter()
        .filter(|l| l.monitor == m.id)
        .map(|l| {
            json!({
                "unit": ref_of(&l.unit),
                "ready_to_close": ready.get(&l.unit).copied().unwrap_or(false),
            })
        })
        .collect();
    json!({
        "project": m.project,
        "repository": m.repository,
        "number": m.number,
        "state": m.record.state.as_str(),
        "ci": m.record.ci.as_str(),
        "reason": m.record.ci_reason.map(CiReason::as_str),
        "checks": m.record.failing_checks,
        "review": m.record.review.as_str(),
        "head": m.record.head,
        "url": m.record.url,
        "ended": m.ended_at.is_some(),
        "units": units,
    })
}

fn record_value(m: &Monitor) -> Value {
    json!({
        "project": m.project,
        "repository": m.repository,
        "number": m.number,
        "state": m.record.state.as_str(),
        "ci": m.record.ci.as_str(),
        "reason": m.record.ci_reason.map(CiReason::as_str),
        "review": m.record.review.as_str(),
    })
}

/// What a report or a watch registered: the poller wakes, and the item of `unit` is reported.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Registration {
    pub unit: Option<String>,
    /// What the steps of its task allow (#3061).
    pub accepted: Vec<AcceptedPr>,
}

/// Serve PR `tool` for `caller` (FR-070, FR-071). `project_of` names a project's identity and
/// labels by any name the call uses; `selection` is a coordinator's (identities). The result and
/// what was registered, if anything.
pub fn serve(
    env: &PrEnv<'_>,
    queue: &QueueEnv<'_>,
    caller: &Caller,
    selection: &[String],
    project_of: &dyn Fn(&str) -> Option<ProjectRepos>,
    tool: &str,
    args: &str,
) -> Result<(Value, Option<Registration>), CoordinatorCallError> {
    let args: Value =
        serde_json::from_str(args).map_err(|e| refusal("invalid_argument", e.to_string()))?;
    match (tool, caller) {
        ("report_pr", Caller::Coordinator { .. }) => Err(refusal(
            "coordinator_report_pr",
            "a coordinator has no unit to report a pull request for; use watch_pr",
        )),
        ("watch_pr" | "list_prs" | "get_pr", Caller::Worker { .. }) => Err(refusal(
            "worker_pr",
            "only a coordinator watches or lists pull requests; use report_pr",
        )),
        ("report_pr", Caller::Worker { unit, .. }) => {
            let number = number_arg(&args)?;
            let repository = args.get("repository").and_then(Value::as_str);
            let more = more_arg(&args)?;
            let (monitor, earlier, accepted) =
                report_pr::run(env, queue, unit, project_of, repository, number, more)?;
            let mut value = record_value(&monitor);
            if earlier {
                value["next"] = json!(format!(
                    "pull request {number} was merged with an earlier part of your task: report the \
                     next one"
                ));
            }
            let unit = (!earlier).then(|| unit.record.id.as_str().to_owned());
            Ok((value, Some(Registration { unit, accepted })))
        }
        ("watch_pr", Caller::Coordinator { id, .. }) => {
            let pr = named_pr(&args)?;
            let task = args.get("task").and_then(Value::as_str);
            let (monitor, unit, accepted) =
                watch_pr::run(env, queue, id, selection, project_of, &pr, task)?;
            let registration = Registration { unit, accepted };
            Ok((record_value(&monitor), Some(registration)))
        }
        ("list_prs", Caller::Coordinator { id, .. }) => {
            let rows = list_prs::run(env, id, project_of)?;
            Ok((json!({ "prs": rows }), None))
        }
        ("get_pr", Caller::Coordinator { id, .. }) => {
            Ok((get_pr::run(env, id, project_of, &named_pr(&args)?)?, None))
        }
        _ => Err(refusal("not_found", "no such tool")),
    }
}

/// `more_follows` of `report_pr`; none when it is left out.
fn more_arg(args: &Value) -> Result<Option<bool>, CoordinatorCallError> {
    match args.get("more_follows") {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Bool(more)) => Ok(Some(*more)),
        Some(_) => Err(refusal(
            "invalid_argument",
            "more_follows must be true or false",
        )),
    }
}

/// The pull request that a call of `watch_pr` or `get_pr` names.
#[derive(Debug, Clone, Copy)]
pub struct NamedPr<'a> {
    /// By any name of the project.
    pub project: &'a str,
    /// Its label; none names the project's only one.
    pub repository: Option<&'a str>,
    pub number: u64,
}

fn named_pr(args: &Value) -> Result<NamedPr<'_>, CoordinatorCallError> {
    let project = args
        .get("project")
        .and_then(Value::as_str)
        .filter(|p| !p.trim().is_empty())
        .ok_or_else(|| refusal("invalid_argument", "project must be one non-empty string"))?;
    Ok(NamedPr {
        project,
        repository: args.get("repository").and_then(Value::as_str),
        number: number_arg(args)?,
    })
}

/// The (project, repository) of `pr`; with a non-empty `selection` the project must be in it.
pub(super) fn target(
    pr: &NamedPr<'_>,
    selection: &[String],
    project_of: &dyn Fn(&str) -> Option<ProjectRepos>,
) -> Result<(String, String), CoordinatorCallError> {
    let named = pr.project;
    let project = project_of(named)
        .filter(|p| selection.is_empty() || selection.contains(&p.identity))
        .ok_or_else(|| {
            refusal(
                "project_not_assigned",
                format!("project {named} is not in your selection; ask the user to add it"),
            )
        })?;
    let repository = repository_of(&project.labels, pr.repository)?;
    Ok((project.identity, repository))
}

/// How long one request to GitHub is waited for when nobody waits for its answer.
const READ_LIMIT: Duration = Duration::from_secs(30);

/// How long a report may take: the daemon that asks for it waits 20 s (#3061).
pub(crate) const CALL_LIMIT: Duration = Duration::from_secs(18);

/// What a report is judged by: GitHub, and the daemon of the worker (#3061).
pub(crate) struct LiveFacts<'a> {
    pub coordination: &'a crate::coordination::service::CoordinationService,
    pub directory: &'a dyn ReadSteps,
    pub handle: &'a tokio::runtime::Handle,
    /// When the call has to end.
    pub until: Instant,
}

impl ReportFacts for LiveFacts<'_> {
    fn read(&self, project: &str, prs: &[PrKey], limit: Duration) -> Vec<PrRead> {
        let rows = self.coordination.projects().rows.list().unwrap_or_default();
        let base = self.coordination.github_api();
        let limit = limit.min(self.until.saturating_duration_since(Instant::now()));
        let mut reads = vec![PrRead::Unreadable(CiReason::NoToken); prs.len()];
        let mut groups: Vec<(SecretToken, Vec<(usize, PrTarget)>)> = Vec::new();
        for (at, (repository, number)) in prs.iter().enumerate() {
            let source = source_in(self.coordination, &rows, project, repository);
            let (Some(repo), Some(token)) = (source.repo, source.token) else {
                continue;
            };
            let target = PrTarget {
                owner: repo.owner().to_owned(),
                name: repo.name().to_owned(),
                number: *number,
            };
            let same = groups
                .iter_mut()
                .find(|(t, of)| t.expose() == token.expose() && of.len() < PRS_PER_REQUEST);
            match same {
                Some((_, of)) => of.push((at, target)),
                None => groups.push((token, vec![(at, target)])),
            }
        }
        // All at once: the time is that of the slowest.
        let base = &base;
        let read = std::thread::scope(|scope| {
            let asked: Vec<_> = groups
                .into_iter()
                .map(|(token, of)| {
                    scope.spawn(move || {
                        let runner = micold_daemon::trackers::github_http::HttpGh::new(base, token);
                        let targets: Vec<PrTarget> = of.iter().map(|(_, t)| t.clone()).collect();
                        let read = read_batch(&runner, &targets, limit);
                        let read =
                            read.unwrap_or_else(|why| vec![PrRead::Unreadable(why); targets.len()]);
                        let at = of.into_iter().map(|(at, _)| at);
                        std::iter::zip(at, read).collect::<Vec<_>>()
                    })
                })
                .collect();
            let done = asked.into_iter().filter_map(|read| read.join().ok());
            done.flatten().collect::<Vec<_>>()
        });
        for (at, read) in read {
            reads[at] = read;
        }
        reads
    }

    fn steps(&self, daemon: &str, flow: &TaskFlowRef) -> Asked {
        match self
            .handle
            .block_on(self.directory.read_steps(daemon, flow))
        {
            Ok(StepsAnswer::Steps(steps)) => {
                self.coordination.steps_told(daemon, flow, &steps);
                Asked::Steps(steps)
            }
            Ok(StepsAnswer::CannotTell) => Asked::CannotTell,
            Ok(StepsAnswer::TooOld) => Asked::TooOld,
            Err(error) => {
                tracing::warn!(daemon, task = flow.task.as_str(), error = %error.message, "steps not read");
                match error.code {
                    ErrorCode::DaemonUnreachable | ErrorCode::NotFound => Asked::NotLinked,
                    _ => Asked::NoAnswer,
                }
            }
        }
    }
}

/// Asks the daemon of `unit` which steps of its task ran before the task goes on without it (#3061 FR-010):
/// what cannot be read stays as it was told last. **Blocking.**
pub(crate) fn pull_steps(
    coordination: &crate::coordination::service::CoordinationService,
    directory: &dyn ReadSteps,
    handle: &tokio::runtime::Handle,
    unit: &StoredUnit,
) {
    let queue = &coordination.queue;
    let task = queue.of_unit(unit.record.id.as_str()).ok().flatten();
    let flow = task.and_then(|task| queue.flows().handed(&task.task.id).ok().flatten());
    if let Some(handed) = flow {
        let facts = LiveFacts {
            coordination,
            directory,
            handle,
            until: Instant::now() + CALL_LIMIT,
        };
        facts.steps(&unit.daemon, &handed.flow);
    }
}

/// The repository a worker's PR is for (FR-070): one of its unit's stored set; a label of the
/// project outside the set is `not_in_unit`, one the project lacks `unknown_repository`.
pub(super) fn link_check(
    unit: &StoredUnit,
    project_of: &dyn Fn(&str) -> Option<ProjectRepos>,
    named: Option<&str>,
) -> Result<String, CoordinatorCallError> {
    let mine = unit_labels(unit);
    match named.filter(|n| !n.is_empty()) {
        Some(n) if mine.iter().any(|l| l == n) => Ok(n.to_owned()),
        Some(n) => {
            let project = project_of(&unit.record.project);
            if project.is_some_and(|p| p.labels.iter().any(|l| l == n)) {
                Err(refusal(
                    "not_in_unit",
                    format!(
                        "{n} is not a repository of this unit: report it from a worker whose task \
                         names that project, or tell the coordinator"
                    ),
                ))
            } else {
                Err(refusal(
                    "unknown_repository",
                    format!("the project has no repository {n}"),
                ))
            }
        }
        None => repository_of(&mine, None),
    }
}

/// Register `unit`'s PR (`repository`, `number`) for its coordinator and link the unit; `None`
/// when another coordinator monitors it.
pub(super) fn register(
    env: &PrEnv<'_>,
    unit: &StoredUnit,
    repository: &str,
    number: u64,
) -> Result<Option<Monitor>, CoordinatorCallError> {
    match env
        .prs
        .register(
            unit.record.coordinator.as_str(),
            &unit.record.project,
            repository,
            number,
            Some(unit.record.id.as_str()),
            env.now,
        )
        .map_err(internal)?
    {
        Registered::Monitor(m) => Ok(Some(*m)),
        Registered::Elsewhere => Ok(None),
    }
}

/// Link the PRs of `unit`'s `done` (FR-070): each its `pr_link`, `linked`, `not_linked` (another
/// coordinator's, a project other than the unit's, or one that could not be judged) or refused for its steps, as
/// `judged` says (#3061). A done never fails for a PR.
pub fn link_done(
    env: &PrEnv<'_>,
    unit: &StoredUnit,
    prs: &[PrRef],
    judged: &Judgement,
) -> Vec<Value> {
    prs.iter()
        .map(|pr| {
            let own = pr.project == unit.record.project;
            let is = |one: &PrKey| own && (&one.0, one.1) == (&pr.repository, pr.number);
            if let Some(refused) = judged.refused.iter().find(|one| is(&one.pr)) {
                return json!({
                    "repository": pr.repository,
                    "number": pr.number,
                    "pr_link": "refused",
                    "missing": refused.lines(),
                    "next": report_done::next_of(refused),
                });
            }
            if let Some((_, why)) = judged.unread.iter().find(|(one, _)| is(one)) {
                return json!({
                    "repository": pr.repository,
                    "number": pr.number,
                    "pr_link": "not_linked",
                    "next": report_done::next_of_unread(why),
                });
            }
            let linked =
                own && matches!(register(env, unit, &pr.repository, pr.number), Ok(Some(_)));
            json!({
                "repository": pr.repository,
                "number": pr.number,
                "pr_link": if linked { "linked" } else { "not_linked" },
            })
        })
        .collect()
}

fn event_subject(event: PrEvent, m: &Monitor) -> String {
    format!("{} {}#{}", event.as_str(), m.repository, m.number)
}

fn event_body(
    event: PrEvent,
    m: &Monitor,
    record: &micold_core::coordination::pr_monitor::PrRecord,
) -> String {
    json!({
        "type": event.as_str(),
        "project": m.project,
        "repository": m.repository,
        "number": m.number,
        "head": record.head,
        "checks": record.failing_checks,
        "reason": record.ci_reason.map(CiReason::as_str),
    })
    .to_string()
}

/// Apply `read` to monitor `m` (FR-073, FR-074, FR-075): store each event (the coordinator's copy,
/// and for `ci_failed` and `review_changes` one per linked unit's worker, `asker gone` when its
/// session ended), then save the record from the version it was read at, then end the monitor when
/// merged or closed; one closed under an open item is read on, as it may be opened again (#2814
/// FR-036). Events are stored before the record under the record's next version, so a
/// crash between the two replays the same keys and stores nothing twice. The pointers to type and
/// whether the record changed.
pub fn apply_read(
    env: &PrEnv<'_>,
    m: &Monitor,
    read: &PrRead,
) -> Result<(Vec<Pointer>, bool), CoordinatorCallError> {
    apply_read_since(env, m, read, super::board::wall_ms())
}

/// [`apply_read`] of a read that started at `started`, Unix milliseconds: the board counts it only
/// for a report made before (#2814 FR-018).
pub(crate) fn apply_read_since(
    env: &PrEnv<'_>,
    m: &Monitor,
    read: &PrRead,
    started: i64,
) -> Result<(Vec<Pointer>, bool), CoordinatorCallError> {
    let next = apply(&m.record, read);
    let events = pr_transitions(&m.record, read);
    let changed = next != m.record;
    let version = m.version + 1;
    let mut pointers = Vec::new();
    if !events.is_empty() {
        // The worker of an item reads `returned` instead (#2814 FR-033).
        let items = env.prs.item_units().map_err(internal)?;
        let links = env.prs.links().map_err(internal)?;
        let units = env.units.units().map_err(internal)?;
        let menv = env.message_env();
        // Its item is on hold: the board shows what was read, and nobody is told until it goes on. An
        // end is told as ever (#2956 FR-007, FR-010).
        let open = env.prs.open_item_units().map_err(internal)?;
        let on_hold = env.prs.held_item_units().map_err(internal)?;
        let mut of_items = links
            .iter()
            .filter(|l| l.monitor == m.id && !l.only_monitored && open.contains(&l.unit))
            .peekable();
        let quiet = of_items.peek().is_some() && of_items.all(|l| on_hold.contains(&l.unit));
        let told = |e: &&PrEvent| !quiet || **e == PrEvent::PrMerged;
        for event in events.iter().filter(told) {
            let body = event_body(*event, m, &next);
            let subject = event_subject(*event, m);
            let key = event_key(
                *event,
                &m.project,
                &m.repository,
                m.number,
                version,
                "coordinator",
            );
            let (_, p) = store_event_about(
                &menv,
                &m.coordinator,
                None,
                &key,
                event.coordinator_event(),
                &subject,
                &body,
            )?;
            pointers.extend(p);
            if !event.to_workers() {
                continue;
            }
            let mine = |l: &&Link| l.monitor == m.id && !items.contains(&l.unit);
            for link in links.iter().filter(mine) {
                let Some(unit) = units.iter().find(|u| u.record.id.as_str() == link.unit) else {
                    continue;
                };
                let Some(session) = unit.session_id.as_deref() else {
                    continue;
                };
                let key = event_key(
                    *event,
                    &m.project,
                    &m.repository,
                    m.number,
                    version,
                    &link.unit,
                );
                let (stored, p) = store_worker_event(
                    &menv,
                    &m.coordinator,
                    session,
                    Some(&link.unit),
                    &key,
                    event.as_str(),
                    &subject,
                    &body,
                )?;
                if unit.record.state == UnitState::Running {
                    pointers.extend(p);
                } else {
                    // FR-074: no delivery to an ended session; the coordinator's copy stands.
                    let patch = StatePatch {
                        asker_gone_at: Some(env.now),
                        pointer_pending: Some(false),
                        ..Default::default()
                    };
                    env.messages.patch(&stored.id, &patch).map_err(internal)?;
                }
            }
        }
    }
    let bump = changed || !events.is_empty();
    // `false`: another reader saved since `m` was read, and this read is not stored.
    let saved = env
        .prs
        .save(
            &m.id,
            m.version,
            &next,
            bump,
            env.now,
            (!matches!(read, PrRead::Unreadable(_))).then_some(started),
        )
        .map_err(internal)?;
    // A monitor ends only on a stored end: ended on a lost save, it would stay `open` for good.
    let over = match next.state {
        _ if !saved => false,
        PrState::Open => false,
        PrState::Merged => true,
        PrState::Closed => {
            let items = env.prs.open_item_units().map_err(internal)?;
            let links = env.prs.links().map_err(internal)?;
            !links
                .iter()
                .any(|l| l.monitor == m.id && items.contains(&l.unit))
        }
    };
    if over {
        env.prs.end(&m.id, env.now).map_err(internal)?;
    }
    Ok((pointers, changed))
}

/// End each open monitor whose linked units are all `done` (at least one linked; FR-075). Whether
/// any ended.
pub fn end_done(env: &PrEnv<'_>) -> Result<bool, CoordinatorCallError> {
    let links = env.prs.links().map_err(internal)?;
    let units = env.units.units().map_err(internal)?;
    let mut ended = false;
    for m in env.prs.open().map_err(internal)? {
        let mine: Vec<&Link> = links.iter().filter(|l| l.monitor == m.id).collect();
        let all_done = !mine.is_empty()
            && mine.iter().all(|l| {
                units
                    .iter()
                    .find(|u| u.record.id.as_str() == l.unit)
                    .is_some_and(|u| u.record.state == UnitState::Done)
            });
        if all_done {
            ended |= env.prs.end(&m.id, env.now).map_err(internal)?;
        }
    }
    Ok(ended)
}

/// Read `targets` (at most [`PRS_PER_REQUEST`]) in one GraphQL request through `runner`: a read
/// each, or the reason class when the request failed (FR-078) or took longer than `limit`.
pub fn read_batch(
    runner: &dyn GhRunner,
    targets: &[PrTarget],
    limit: Duration,
) -> Result<Vec<PrRead>, CiReason> {
    let args: Vec<String> = [
        "api".to_owned(),
        "graphql".to_owned(),
        "--hostname".to_owned(),
        "github.com".to_owned(),
        "--include".to_owned(),
        "-f".to_owned(),
        format!("query={}", read_query(targets)),
    ]
    .to_vec();
    let outcome = runner.run(args, limit);
    let RunOutcome::Exited { stdout, .. } = &outcome else {
        return Err(CiReason::Unavailable);
    };
    let response = micold_core::review::pull_request::split_response(stdout);
    let status = response.as_ref().map(|r| r.status);
    let body: Value = response
        .as_ref()
        .and_then(|r| serde_json::from_slice(r.body).ok())
        .unwrap_or_default();
    let reason = reason_of(&outcome);
    match status {
        Some(200) if reason != CiReason::RateLimited && body["data"].is_object() => Ok((0
            ..targets.len())
            .map(|i| parse_read(&body["data"], i))
            .collect()),
        _ => Err(reason),
    }
}

/// Why `outcome`, an answer with its status line that is of no use, could not be read (FR-078).
pub(super) fn reason_of(outcome: &RunOutcome) -> CiReason {
    let RunOutcome::Exited { stdout, .. } = outcome else {
        return CiReason::Unavailable;
    };
    let limited = matches!(
        micold_core::review::pull_request::reading_failure(outcome, 0),
        micold_core::review::pull_request::ReadingFailure::RateLimited { .. }
    );
    match micold_core::review::pull_request::split_response(stdout).map(|r| r.status) {
        _ if limited => CiReason::RateLimited,
        Some(401) => CiReason::TokenRefused,
        Some(403 | 404) => CiReason::NoAccess,
        Some(429) => CiReason::RateLimited,
        _ => CiReason::Unavailable,
    }
}

/// The GitHub repository and token to read monitor `m` with: `None` token is `no_token`.
#[derive(Default)]
pub struct Source {
    /// The repository on GitHub.
    pub repo: Option<GithubRepo>,
    /// The token's value.
    pub token: Option<micold_core::access::scoped_credential::SecretToken>,
}

/// One poll cycle over `monitors` (the open ones): group by token and repository source, read in
/// batches of [`PRS_PER_REQUEST`], apply each read. `source_of` resolves a monitor's repository
/// and token; `runner_of` makes the runner for a token. A call that has to end by `until` leaves what it
/// has no time for as it is known. The pointers and whether any record changed.
pub fn poll_once(
    env: &PrEnv<'_>,
    monitors: &[Monitor],
    source_of: &dyn Fn(&Monitor) -> Source,
    runner_of: &dyn Fn(micold_core::access::scoped_credential::SecretToken) -> Box<dyn GhRunner>,
    until: Option<Instant>,
) -> Result<(Vec<Pointer>, bool), CoordinatorCallError> {
    let mut pointers = Vec::new();
    let mut changed = false;
    // Grouped by the token's value, so one request reads every PR one token reaches.
    let mut groups: Vec<(
        micold_core::access::scoped_credential::SecretToken,
        Vec<(&Monitor, PrTarget)>,
    )> = Vec::new();
    for m in monitors {
        let source = source_of(m);
        let (Some(repo), Some(token)) = (source.repo, source.token) else {
            let (p, c) = apply_read(env, m, &PrRead::Unreadable(CiReason::NoToken))?;
            pointers.extend(p);
            changed |= c;
            continue;
        };
        let target = PrTarget {
            owner: repo.owner().to_owned(),
            name: repo.name().to_owned(),
            number: m.number,
        };
        match groups
            .iter_mut()
            .find(|(t, _)| t.expose() == token.expose())
        {
            Some((_, list)) => list.push((m, target)),
            None => groups.push((token, vec![(m, target)])),
        }
    }
    for (token, list) in groups {
        let runner = runner_of(token);
        for chunk in list.chunks(PRS_PER_REQUEST) {
            let left = until.map_or(READ_LIMIT, |until| {
                READ_LIMIT.min(until.saturating_duration_since(Instant::now()))
            });
            if left.is_zero() {
                continue;
            }
            let targets: Vec<PrTarget> = chunk.iter().map(|(_, t)| t.clone()).collect();
            let started = super::board::wall_ms();
            let reads = read_batch(&*runner, &targets, left);
            for (i, (m, _)) in chunk.iter().enumerate() {
                let read = match &reads {
                    Ok(reads) => reads[i].clone(),
                    Err(reason) => PrRead::Unreadable(*reason),
                };
                let (p, c) = apply_read_since(env, m, &read, started)?;
                pointers.extend(p);
                changed |= c;
            }
        }
    }
    changed |= end_done(env)?;
    Ok((pointers, changed))
}

/// Reads the open pull requests linked to `unit` now, for a report that is judged on a fresh read
/// (#2814 FR-018). The pointers to type.
pub fn refresh(
    env: &PrEnv<'_>,
    unit: &str,
    source_of: &dyn Fn(&Monitor) -> Source,
    runner_of: &dyn Fn(micold_core::access::scoped_credential::SecretToken) -> Box<dyn GhRunner>,
    until: Instant,
) -> Result<Vec<Pointer>, CoordinatorCallError> {
    let links = env.prs.links().map_err(internal)?;
    let mine: Vec<Monitor> = env
        .prs
        .open()
        .map_err(internal)?
        .into_iter()
        .filter(|m| links.iter().any(|l| l.monitor == m.id && l.unit == unit))
        .collect();
    Ok(poll_once(env, &mine, source_of, runner_of, Some(until))?.0)
}

/// A monitor as the client sees it (#2778 M6, FR-071, FR-079): no token, no daemon; `head` short.
pub fn pr_row(m: &Monitor, links: &[Link]) -> micold_core::platform::client_api::messages::PrRow {
    micold_core::platform::client_api::messages::PrRow {
        key: m.key(),
        coordinator: m.coordinator.clone(),
        project: m.project.clone(),
        repository: m.repository.clone(),
        number: m.number,
        state: m.record.state,
        ci: m.record.ci,
        ci_reason: m.record.ci_reason,
        failing_checks: m.record.failing_checks.clone(),
        checks: m
            .record
            .details
            .checks
            .iter()
            .map(
                |c| micold_core::platform::client_api::messages::FailingCheck {
                    name: c.name.clone(),
                    url: c.url.clone(),
                },
            )
            .collect(),
        review: m.record.review,
        head: m.record.head.as_ref().map(|h| h.chars().take(7).collect()),
        head_full: m.record.head.clone(),
        url: m.record.url.clone(),
        units: links
            .iter()
            .filter(|l| l.monitor == m.id)
            .map(|l| l.unit.clone())
            .collect(),
        ended: m.ended_at.is_some(),
    }
}

/// Sets each child's PRs from its linked monitors (the latest per repository, FR-076) and its
/// `ready_to_close` from [`readiness`]; a child with no monitor keeps the PRs its `done` named.
pub fn mark_children(
    rows: &mut [micold_core::platform::client_api::messages::ChildRow],
    monitors: &[Monitor],
    links: &[Link],
    units: &[StoredUnit],
    more_to_come: &BTreeSet<String>,
) {
    use micold_core::platform::client_api::messages::ChildPr;
    let ready = readiness(monitors, links, units, more_to_come);
    for row in rows {
        row.ready_to_close = ready.get(&row.unit).copied().unwrap_or(false);
        let mut latest: BTreeMap<&str, u64> = BTreeMap::new();
        for link in links.iter().filter(|l| l.unit == row.unit) {
            if let Some(m) = monitors.iter().find(|m| m.id == link.monitor) {
                latest.insert(&m.repository, m.number);
            }
        }
        if !latest.is_empty() {
            row.prs = latest
                .into_iter()
                .map(|(repository, number)| ChildPr {
                    repository: repository.to_owned(),
                    number,
                })
                .collect();
        }
    }
}

impl crate::coordination::service::CoordinationService {
    /// The PR monitors of `coordinator`, or of every coordinator (#2778 M6, `list_prs`, the
    /// feed's `prs`). **Blocking.**
    pub fn pr_views(
        &self,
        coordinator: Option<&str>,
    ) -> Result<Vec<micold_core::platform::client_api::messages::PrRow>, CoordinatorCallError> {
        if let Some(only) = coordinator {
            if !self.coordinator_ids()?.iter().any(|id| id == only) {
                return Err(refusal("not_found", "no such coordinator"));
            }
        }
        let monitors = self.prs.list(coordinator).map_err(internal)?;
        let links = self.prs.links().map_err(internal)?;
        Ok(monitors.iter().map(|m| pr_row(m, &links)).collect())
    }

    /// [`mark_children`] over the stored monitors. **Blocking.**
    pub(crate) fn mark_prs(
        &self,
        rows: &mut [micold_core::platform::client_api::messages::ChildRow],
    ) -> Result<(), CoordinatorCallError> {
        let monitors = self.prs.list(None).map_err(internal)?;
        if monitors.is_empty() {
            return Ok(());
        }
        let links = self.prs.links().map_err(internal)?;
        let units = self.units.units().map_err(internal)?;
        let more = self.prs.units_with_more_to_come().map_err(internal)?;
        mark_children(rows, &monitors, &links, &units, &more);
        Ok(())
    }
}

/// The seconds between cycles: [`POLL_ENV`] when set, else 20 (R15).
pub fn poll_interval() -> std::time::Duration {
    let secs = std::env::var(POLL_ENV)
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
        .filter(|s| *s >= 1)
        .unwrap_or(micold_core::coordination::pr_monitor::POLL_SECS);
    std::time::Duration::from_secs(secs)
}

/// The URL of repository `label` of project `identity`: its stored URL, else the project's, else
/// the one a `remote:` identity names (a project registered from a daemon's clone stores none).
pub fn repository_url_of(
    identity: &str,
    label: &str,
    rows: &[crate::workspaces::projects_store::ProjectRow],
) -> Option<String> {
    let row = rows.iter().find(|r| r.identity == identity);
    row.and_then(|row| {
        row.repositories
            .iter()
            .find(|r| r.label == label)
            .map_or_else(
                || row.repository_url.clone(),
                |r| {
                    // The row's own URL is that of the harness repository.
                    let of_row = row.repository_url.clone().filter(|_| r.harness);
                    r.url.clone().or(of_row)
                },
            )
    })
    .filter(|url| !url.trim().is_empty())
    .or_else(|| {
        identity
            .strip_prefix("remote:")
            .map(|rest| format!("https://{rest}"))
    })
}

/// The repository and token of the repository `label` of `project`.
pub(crate) fn source_in(
    coordination: &crate::coordination::service::CoordinationService,
    rows: &[crate::workspaces::projects_store::ProjectRow],
    project: &str,
    label: &str,
) -> Source {
    let url = repository_url_of(project, label, rows);
    let repo = url.as_deref().and_then(GithubRepo::from_remote_url);
    let token = match coordination
        .tokens()
        .resolve_for_repository(project, url.as_deref())
    {
        Ok(crate::trackers::tokens::ChosenToken::Token { value, .. }) => Some(value),
        _ => None,
    };
    Source { repo, token }
}

/// One cycle of the shared poller over the orchestrator's stores: reads every open monitor, stores
/// the events, types the pointers. Whether a monitor is still open. **Blocking.**
fn cycle(
    coordination: &crate::coordination::service::CoordinationService,
    directory: &dyn super::daemons::SendPrompt,
    handle: &tokio::runtime::Handle,
) -> bool {
    let open = match coordination.prs.open() {
        Ok(open) if !open.is_empty() => open,
        Ok(_) => return false,
        Err(error) => {
            tracing::warn!(%error, "PR poller: monitors not read");
            return true;
        }
    };
    let rows = coordination.projects().rows.list().unwrap_or_default();
    let source_of = |m: &Monitor| source_in(coordination, &rows, &m.project, &m.repository);
    let base = coordination.github_api();
    let runner_of = |token| -> Box<dyn GhRunner> {
        Box::new(micold_daemon::trackers::github_http::HttpGh::new(
            &base, token,
        ))
    };
    let env = PrEnv {
        prs: &coordination.prs,
        messages: &*coordination.messages,
        units: &*coordination.units,
        now: coordination.now(),
        facts: &NoFacts,
    };
    match poll_once(&env, &open, &source_of, &runner_of, None) {
        Ok((pointers, changed)) => {
            if changed || !pointers.is_empty() {
                coordination.messages_changed();
            }
            super::coordinator_calls::deliver_or_park(coordination, directory, handle, &pointers);
        }
        Err(error) => tracing::warn!(error = %error.message, "PR poller: a cycle failed"),
    }
    // A read may move an item on, also when it says what was known before its report.
    super::queue::board_changed(coordination, directory, handle, false);
    coordination
        .prs
        .open()
        .map_or(true, |open| !open.is_empty())
}

/// The pull requests of `unit`'s item are reported now. When something brought the item back before,
/// GitHub is read first, so that a push the poller did not see yet counts and the failure that
/// brought it back does not (#2814 FR-018). `accepted` are those that the steps of its task allow (#3061). The
/// call ends by `until`. The pointers to type. **Blocking.**
pub(crate) fn reported_fresh(
    coordination: &crate::coordination::service::CoordinationService,
    env: &PrEnv<'_>,
    unit: &str,
    accepted: &[AcceptedPr],
    until: Instant,
) -> Result<Vec<Pointer>, CoordinatorCallError> {
    let queue = coordination.queue_env();
    let at = super::board::wall_ms();
    let mut read = Vec::new();
    if super::board::returned_before(&queue, unit)? {
        let rows = coordination.projects().rows.list().unwrap_or_default();
        let source_of = |m: &Monitor| source_in(coordination, &rows, &m.project, &m.repository);
        let base = coordination.github_api();
        let runner_of = |token| -> Box<dyn GhRunner> {
            Box::new(micold_daemon::trackers::github_http::HttpGh::new(
                &base, token,
            ))
        };
        read = refresh(env, unit, &source_of, &runner_of, until)?;
    }
    let reported = super::board::reported_with(&queue, unit, at, accepted);
    let (moved, mut pointers) = super::board::judged(&queue, reported, read)?;
    pointers.extend(moved);
    Ok(pointers)
}

/// Run the shared poller (R15): a cycle every `every`, else [`poll_interval`], while a monitor is open, else wait
/// for a registration. The first cycle after a boot is the reconcile read of FR-077.
pub(crate) fn watch(
    shared: std::sync::Weak<crate::platform::runtime::Shared>,
    coordination: std::sync::Arc<crate::coordination::service::CoordinationService>,
    every: Option<std::time::Duration>,
) {
    tokio::spawn(async move {
        let wake = std::sync::Arc::clone(&coordination.prs_wake);
        loop {
            let Some(strong) = shared.upgrade() else {
                return;
            };
            let services = strong.services().cloned();
            let directory: std::sync::Arc<dyn super::daemons::SendPrompt> = std::sync::Arc::new(
                crate::fleet::directory::InProcess::new(strong).with_services(services),
            );
            let handle = tokio::runtime::Handle::current();
            let store = std::sync::Arc::clone(&coordination);
            let open = tokio::task::spawn_blocking(move || cycle(&store, &*directory, &handle))
                .await
                .unwrap_or(true);
            if open {
                tokio::select! {
                    () = tokio::time::sleep(every.unwrap_or_else(poll_interval)) => {}
                    () = wake.notified() => {}
                }
            } else {
                wake.notified().await;
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::workspaces::projects_store::ProjectRow;
    use micold_core::workspaces::repository::Repository;

    fn row(identity: &str, url: Option<&str>, repositories: Vec<Repository>) -> ProjectRow {
        ProjectRow {
            identity: identity.to_owned(),
            repository_url: url.map(str::to_owned),
            repositories,
            ..ProjectRow::default()
        }
    }

    #[test]
    fn a_project_with_no_stored_url_is_read_at_the_repository_its_identity_names() {
        // A project registered from a daemon's clone has no repository URL of its own (#2778 M6,
        // kind `prs`): the poller still reads its PRs where its identity points.
        let rows = [row("remote:github.com/octo/repo", None, Vec::new())];
        let url = repository_url_of("remote:github.com/octo/repo", "repo", &rows);
        assert_eq!(
            url.as_deref().and_then(GithubRepo::from_remote_url),
            GithubRepo::from_remote_url("https://github.com/octo/repo")
        );
        let unregistered = repository_url_of("remote:github.com/octo/repo", "repo", &[]);
        assert!(unregistered.is_some());
        let local = repository_url_of(
            "local:d1:/srv/p",
            "p",
            &[row("local:d1:/srv/p", None, Vec::new())],
        );
        assert_eq!(local, None);
    }

    #[test]
    fn a_stored_repository_url_wins_over_the_identity() {
        let extra = Repository {
            id: "r2".into(),
            label: "lib".into(),
            url: Some("https://github.com/octo/lib".into()),
            default_branch: None,
            harness: false,
        };
        let rows = [row(
            "remote:github.com/octo/repo",
            Some("https://github.com/acme/repo.git"),
            vec![extra],
        )];
        assert_eq!(
            repository_url_of("remote:github.com/octo/repo", "lib", &rows).as_deref(),
            Some("https://github.com/octo/lib")
        );
        assert_eq!(
            repository_url_of("remote:github.com/octo/repo", "repo", &rows).as_deref(),
            Some("https://github.com/acme/repo.git")
        );
    }
}
