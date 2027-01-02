//! The board over the SQL store (#2814, FR-001 to FR-019, migration 0026): the only writer of
//! phases. A write takes the tenant's `board_versions` row first, so two orchestrator processes
//! never judge the same free slot (research R2); then it reads the items, their facts and limits,
//! runs the pure rules (`micold_core::coordination::board`) and stores what changed with one
//! `board_moves` row per move.

use std::collections::{BTreeMap, BTreeSet};

use crate::platform::store::{Keyed, Reading};
use micold_core::access::audit::NewAuditEntry;
use micold_core::coordination::board::{
    absorb, answer_resumes, asks_for_pod, lacks_pod_only, merged_without_approval, needs_worker,
    observe, settle, wants_session, AutoFix, BlockCause, Board, Change, Checks, Ending, Evidence,
    Facts, FirstMark, Follow, Given, Handoff, HoldEnd, Item, ItemState, Judged, Machine, MoveCause,
    Open, Phase, PrFacts, PrTrouble, ReviewClock, Slot, StartState, Trouble, TroubleRecord, Want,
    Worker,
};
use micold_core::coordination::kanban::{KanbanDefaults, KanbanOverride, NO_CHECKS_AFTER_SECS};
use micold_core::coordination::message::{
    NewMessage, Outcome, PrRef, StoredMessage, RUNTIME_SENDER,
};
use micold_core::coordination::pr_monitor::{Ci, CiReason, Mergeable, PrState, ReviewLink};
use micold_core::coordination::settings::approval::{
    settle as settle_waivers, shown, ApprovalTask, ApprovalValues, CoordinatorValues,
    ProjectValues, Shown, Waiver,
};
use micold_core::coordination::settings::{
    Approval, CoordinatorSettings, InForce, TaskSettings, APPROVAL_REQUIRED, APPROVAL_WAIVED,
};
use micold_core::coordination::unit::{StoredUnit, UnitState};
use micold_core::coordination::worker_place::PodAt;
use micold_core::coordination::worker_pod::{WorkerRecord, WorkerState};
use micold_core::fleet::store::StoreError;
use micold_core::platform::client_api::flow_refusal::FlowRefusal;
use sqlx::any::AnyRow;
use sqlx::{AnyConnection, Row};

use super::auto_fix::fixes_itself;
use super::beside_store::{Beside, LastStart, Wrote};
use super::board::PHASE_OPEN_EVENT;
use super::decisions_store::StoredDecision;
use super::go_ahead_store::GivenAnswer;
use super::holds::HoldNote;
use super::messages::BOUNCE_QUESTION;
use super::pr_watch::CALL_LIMIT;
use super::queue_store::{json_of, Failure, HandoffGiven, SqlQueueStore, StoredTask, COLUMNS};
use super::settings_store::{set_in, Of};
use super::task_flows_store::FixedFlow;
use super::task_steps_store::{
    over_in, pr_text, reports_in, write_reports_in, AcceptedReport, PrKey, StandingRefusal,
    StepReports,
};
use super::worker_pods_store::{rows_in, PodWrite};
use crate::fleet::provisioning::PROVISIONED_ID_PREFIX;

/// An unread `phase_open` event about the last move of a task that is in IMPLEMENT (#2903).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct GoOn {
    pub message: String,
    pub task: String,
    /// The number of the move.
    pub seq: i64,
    pub coordinator: String,
    /// The worker's session, which the event is addressed to.
    pub session: String,
    /// A line for it is outstanding.
    pub line_made: bool,
}

/// What a board run knows from outside the queue's tables.
#[derive(Clone, Copy)]
pub struct Reads<'a> {
    /// Every unit.
    pub units: &'a [StoredUnit],
    /// The selections (project identities) that were read, by coordinator. The project marks of a
    /// coordinator that is not here stay as they are.
    pub selections: &'a BTreeMap<String, Vec<String>>,
    /// The registry's project identities, when they were read.
    pub registry: Option<&'a BTreeSet<String>>,
    /// The coordinator that is being removed.
    pub removed: Option<&'a str>,
    /// The units whose workspace is gone, when the daemons were looked at. Without it a mark stays.
    pub lost: Option<&'a BTreeSet<String>>,
    /// The units whose worker was dead and runs again (#2904), as [`super::board_sessions::run`] saw.
    pub back: Option<&'a BTreeSet<String>>,
    /// The daemons as last looked at. Without it a mark of one without a pod stays.
    pub daemons: Option<&'a DaemonLooks>,
    /// The daemons were looked at just now, for this very run: only then it gives room on them.
    pub fresh: bool,
    /// Unix seconds.
    pub now: i64,
}

/// The daemons as the exit watch last saw them (#2904 FR-018). One that is in neither set is away for
/// a short time, waits for an update, or was not seen yet.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DaemonLooks {
    /// Those that answer.
    pub online: BTreeSet<String>,
    /// Those that do not answer for longer than a worker's own pod may.
    pub away: BTreeSet<String>,
}

/// The recorded plan of an item and the state of its comment, without its text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlanInfo {
    /// Unix seconds.
    pub recorded_at: i64,
    /// Whether the latest version is on the issue.
    pub posted: bool,
    /// The class of the last failed post.
    pub post_error: Option<String>,
}

/// How long a run holds a plan it posts, in seconds; after that another takes over.
const CLAIM_SECS: i64 = 60;

/// A plan to post on its issue.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DuePlan {
    /// The task.
    pub task: String,
    /// Its title.
    pub title: String,
    /// Its project's identity.
    pub project: String,
    /// The label of the issue's repository.
    pub repository: String,
    /// The issue's number.
    pub issue: u64,
    /// The plan.
    pub body: String,
    /// The version of the plan that `body` is.
    pub version: i64,
    /// Unix seconds.
    pub recorded_at: i64,
    /// The comment that holds an earlier version.
    pub comment: Option<String>,
}

/// What the worker of an item reads about one of its latest pull requests (FR-033).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PrReport {
    /// What of it failed; its checks are empty when nothing did.
    pub failure: Failure,
    /// It is open and its checks fail.
    pub failing: bool,
    /// The review that asks for changes.
    pub review: Option<ReviewLink>,
    /// Its base branch, once a read named it.
    pub base: Option<String>,
    /// It is behind a base it has to be up to date with.
    pub behind: bool,
}

/// The request id of the question that the return numbered `seq` raises (FR-035).
pub fn bounce_request(task: &str, seq: i64) -> String {
    format!("{}{seq}", bounce_requests(task))
}

/// What the request ids of all these questions of `task` start with.
pub(crate) fn bounce_requests(task: &str) -> String {
    format!("bounce_limit:{task}:")
}

/// The board of one tenant with everything its readers show.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Loaded {
    /// The tasks on hold whose worker the last look did not see stopped (#2956).
    pub unstopped: BTreeSet<String>,
    /// The stored tasks, in queue order.
    pub tasks: Vec<StoredTask>,
    /// The items and limits the rules read.
    pub board: Board,
    /// What the checks of each started item say.
    pub checks: BTreeMap<String, Checks>,
    /// The plans, by task.
    pub plans: BTreeMap<String, PlanInfo>,
    /// The projects with a limit or rule of their own.
    pub overrides: BTreeMap<String, KanbanOverride>,
    /// The global default of `auto_start`, apart from any project's own value.
    pub auto_start_default: bool,
    pub(crate) facts: BTreeMap<String, Facts>,
    /// The values of each coordinator, auto fix (#3072) among them.
    pub settings: BTreeMap<String, CoordinatorSettings>,
    /// What the approval of each task comes from (#3247, FR-003).
    pub approval: ApprovalValues,
    /// The pull requests ever linked to each task (#3247 R4).
    prs: BTreeMap<String, BTreeSet<String>>,
    /// The approval of each task as computed from the rest; see [`Self::refresh_approvals`].
    approvals: BTreeMap<String, Shown>,
    /// What was decided, void and finished ones too.
    pub(crate) decisions: Vec<StoredDecision>,
    moves: Vec<Change>,
    plan_write: Option<(String, String)>,
    /// The flow of the task that is claimed (#3060).
    flow_write: Option<(String, FixedFlow)>,
    /// How the last report of each item stands.
    judged: BTreeMap<String, Judged>,
    /// The latest pull requests of each item.
    reports: BTreeMap<String, Vec<PrReport>>,
    /// Since when each mark holds, Unix seconds.
    block_since: BTreeMap<(String, BlockCause), i64>,
    /// The items whose user answered the question about their failed checks.
    let_go: BTreeSet<String>,
    /// The items whose plan does not hold any more.
    plan_dropped: Vec<String>,
    /// The units whose worker is done with, although their item is not (#3060 FR-013).
    closed_units: Vec<String>,
    /// What a person's orders tell and leave in the audit log, stored with them (#2956).
    pub(super) told: Vec<NewMessage>,
    pub(super) audited: Vec<NewAuditEntry>,
    /// The tasks that are Done and whose hand-off still needs its worker (#3060 FR-030).
    pub(super) handing_off: BTreeSet<String>,
    /// The user's answer about the trouble of an item, stored with what it changes (#3072).
    pub(super) answered: Option<GivenAnswer>,
    /// How the wait of an item for the user's go-ahead ended in this step, by task.
    pub(super) hold_ends: BTreeMap<String, HoldEnd>,
    /// The worker pods that are starting, by task, and what this change makes of those and of the pods
    /// that were given back (#2956 FR-031, #2968).
    pub(super) starting: BTreeMap<String, WorkerRecord>,
    pub(super) pods: Vec<PodWrite>,
    /// The rows of the workers' pods, once the host was looked at.
    pub(super) workers: Vec<WorkerRecord>,
    /// What became of the reports of each task's pull requests (#3061).
    pub(super) step_reports: StepReports,
    /// When a pull request of a unit was last read as merged or closed, once a refusal stands.
    prs_over: BTreeMap<(String, PrKey), i64>,
}

/// A report that the steps of its task allow (#3061).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AcceptedPr {
    /// The pull request.
    pub pr: PrKey,
    /// Its commit; empty when it was not read.
    pub commit: String,
    /// When its judgement began, Unix milliseconds: of two reports at the same time the later judged one counts.
    pub at: i64,
}

impl Loaded {
    /// The approval in force of `task` and its source (#3247, FR-003).
    pub fn approval_of(&self, task: &StoredTask) -> InForce<Approval> {
        let of = &task.task;
        match self.approvals.get(&of.id) {
            Some(shown) => shown.in_force.clone(),
            None => self.approval.in_force(&of.coordinator, &of.project),
        }
    }

    /// The own choice, the approval in force and the default of the task `id` (#3247, FR-006).
    pub fn approval_shown(&self, id: &str) -> Option<&Shown> {
        self.approvals.get(id)
    }

    /// The projects whose own value needs no approval of the owner.
    pub fn approval_off(&self) -> BTreeSet<String> {
        let off = self.approval.projects.iter().filter(|(_, p)| !p.required);
        off.map(|(identity, _)| identity.clone()).collect()
    }

    /// Every task as the preview of an approval change reads it, ended ones too.
    pub(crate) fn approval_tasks(&self) -> Vec<ApprovalTask> {
        let row = |t: &StoredTask| ApprovalTask {
            id: t.task.id.clone(),
            project: t.task.project.clone(),
            coordinator: t.task.coordinator.clone(),
            phase: match &t.place {
                ItemState::Open(open) => Some(open.phase),
                ItemState::Ended(_) => None,
            },
            title: t.task.title.clone(),
            issue: t.issue.clone(),
            prs: {
                let linked = self.prs.get(&t.task.id).into_iter().flatten();
                linked.chain(&t.follow.reported).cloned().collect()
            },
            created_at: t.created_at,
            required: t.settings.approval_required,
            waived: t.settings.approval_waived.clone(),
        };
        self.tasks.iter().map(row).collect()
    }

    /// Sets the approval of `coordinator`, so that the rules that run after it read the new value.
    pub(crate) fn set_approval(&mut self, coordinator: &str, value: Option<Approval>) {
        if let Some(own) = self.settings.get_mut(coordinator) {
            own.approval = value;
        }
        if let Some(own) = self.approval.coordinators.get_mut(coordinator) {
            own.approval = value;
        }
        self.refresh_approvals();
    }

    /// Computes the approval of every task again and puts it into the facts of the open ones, after
    /// a value, an override or a link changed.
    pub(crate) fn refresh_approvals(&mut self) {
        self.approvals = shown(&self.approval_tasks(), &self.approval);
        for t in self.tasks.iter().filter(|t| t.is_open()) {
            if let Some(facts) = self.facts.get_mut(&t.task.id) {
                let held = self.approvals.get(&t.task.id);
                facts.approval_off =
                    held.is_some_and(|s| s.in_force.value == Approval::NotRequired);
            }
        }
    }

    /// Marks the waivers that are void as the values are now (#3247 R5), so that they stay void
    /// whatever changes next. The marked waivers, by task, for the caller to store.
    pub(crate) fn settle_approvals(&mut self) -> Vec<(String, Waiver)> {
        let voided = settle_waivers(&mut self.approval_tasks(), &self.approval);
        let mut marks = Vec::new();
        for t in &mut self.tasks {
            let Some(by) = voided.get(&t.task.id) else {
                continue;
            };
            if let Some(waiver) = t.settings.approval_waived.as_mut() {
                waiver.void_by = Some(by.clone());
                marks.push((t.task.id.clone(), waiver.clone()));
            }
        }
        marks
    }

    /// The refused reports of the task `id` that stand (#3061 FR-016).
    pub fn refusals(&self, id: &str) -> Vec<(&PrKey, &StandingRefusal)> {
        let of = self.step_reports.get(id).into_iter().flatten();
        of.filter_map(|(pr, reports)| Some((pr, reports.refusal.as_ref()?)))
            .collect()
    }

    /// The newest accepted pull request of the repository of `pr` that is newer than it.
    fn newer_accepted(&self, id: &str, (repository, number): &PrKey) -> Option<PrKey> {
        let of = self.step_reports.get(id)?.iter().rev();
        let mut newer = of.filter(|((of, at), reports)| {
            of == repository && at > number && reports.accepted.is_some()
        });
        newer.next().map(|(pr, _)| pr.clone())
    }

    /// Keeps that the reports of `accepted` were accepted for the task `id`: their refusals are over, but for one
    /// of another commit that was judged later.
    pub fn accept(&mut self, id: &str, accepted: &[AcceptedPr]) {
        for one in accepted {
            let of = self.step_reports.entry(id.to_owned()).or_default();
            let reports = of.entry(one.pr.clone()).or_default();
            if reports.accepted.as_ref().is_none_or(|old| old.at <= one.at) {
                let (commit, at) = (one.commit.clone(), one.at);
                reports.accepted = Some(AcceptedReport { commit, at });
            }
            let later = |old: &StandingRefusal| old.at > one.at && old.commit != one.commit;
            reports.refusal = reports.refusal.take().filter(later);
        }
    }

    /// Keeps that the report of `pr` of the task `id` is refused. Not when it would be over at once, as a newer
    /// one of its repository is accepted: then that one. Nor when another report of it came first that was
    /// judged later, or was accepted for the same commit.
    pub fn refuse(&mut self, id: &str, pr: &PrKey, refusal: StandingRefusal) -> Option<PrKey> {
        let newer = self.newer_accepted(id, pr);
        if newer.is_none() {
            let of = self.step_reports.entry(id.to_owned()).or_default();
            let reports = of.entry(pr.clone()).or_default();
            let accepted = reports.accepted.as_ref();
            let accepted =
                accepted.is_some_and(|one| one.commit == refusal.commit || one.at > refusal.at);
            let later = reports
                .refusal
                .as_ref()
                .is_some_and(|one| one.at > refusal.at);
            if !accepted && !later {
                reports.refusal = Some(refusal);
            }
        }
        newer
    }

    /// Ends each refusal that a fact ended (#3061 FR-016), and puts those that stand into the facts.
    fn end_refusals(&mut self) {
        let ids: Vec<String> = self.step_reports.keys().cloned().collect();
        for id in ids {
            let task = self.task(&id);
            let works = task.filter(|t| t.is_open() && !t.place_in(Phase::Todo));
            let unit = works.and_then(|t| t.unit.clone());
            let ended = |(pr, refusal): &(&PrKey, &StandingRefusal)| {
                let read = |unit: &String| self.prs_over.get(&(unit.clone(), (*pr).clone()));
                works.is_none()
                    || self.newer_accepted(&id, pr).is_some()
                    || unit
                        .as_ref()
                        .and_then(read)
                        .is_some_and(|at| *at >= refusal.at)
            };
            let (over, stand): (Vec<_>, Vec<_>) = self.refusals(&id).into_iter().partition(ended);
            let over: Vec<PrKey> = over.into_iter().map(|(pr, _)| pr.clone()).collect();
            let stand = stand.into_iter().map(|(pr, _)| pr_text(pr)).collect();
            for reports in self.step_reports.get_mut(&id).into_iter().flatten() {
                if over.contains(reports.0) {
                    reports.1.refusal = None;
                }
            }
            if let Some(facts) = self.facts.get_mut(&id) {
                facts.refused = stand;
            }
        }
    }

    /// The stored task `id`.
    pub fn task(&self, id: &str) -> Option<&StoredTask> {
        self.tasks.iter().find(|t| t.task.id == id)
    }

    /// Whether the item `id` needs a live session of its worker (FR-030): one that is Done does for its
    /// hand-off.
    pub fn wants_session(&self, id: &str) -> bool {
        let open = |i| wants_session(i, self.judged(id));
        self.hands_off(id) || self.board.item(id).is_some_and(open)
    }

    /// Whether the hand-off of the task `id` still needs its worker, so that its unit is not closed
    /// (#3060 FR-030).
    pub fn hands_off(&self, id: &str) -> bool {
        self.handing_off.contains(id)
    }

    /// [`Self::wants_session`] of a board that was only read, whose reports nobody has judged yet: one that GitHub
    /// was not read for since asks for no session.
    pub(super) fn wants_session_as_read(&self, id: &str) -> bool {
        self.board.item(id).is_some_and(|item| {
            let facts = self.facts.get(id).cloned().unwrap_or_default();
            let judged = observe(&self.board, item, &facts)
                .map_or_else(|| self.judged(id), |seen| seen.judged);
            wants_session(item, judged)
        }) || self.hands_off(id)
    }

    /// Whether an unread answer resumes the parked worker of the item `id` (#2899).
    pub fn answer_resumes(&self, id: &str) -> bool {
        self.board.item(id).is_some_and(answer_resumes)
    }

    /// Whether the item `id` is in IMPLEMENT, needs its worker and has no open pull request that was
    /// reported: the end of a turn then looks for one that was not (#2900 FR-001). So it does beside a refused
    /// report (#3061 FR-013).
    pub fn awaits_report(&self, id: &str) -> bool {
        self.wants_session(id)
            && self
                .board
                .item(id)
                .is_some_and(|i| i.open().is_some_and(|o| o.phase == Phase::Implement))
            && self.facts.get(id).is_none_or(|f| {
                !f.refused.is_empty() || f.prs.iter().all(|p| p.state != PrState::Open)
            })
    }

    /// [`Self::wants_session`] as if its worker was not dead, also once the item gave its slot up
    /// (#2904). One that waits for room needs none until it has it.
    pub fn needs_worker(&self, id: &str) -> bool {
        self.board.item(id).is_some_and(|item| {
            let waits = |o: &Open| matches!(o.slot, Slot::AfterHold { .. });
            !item.open().is_some_and(waits) && needs_worker(item, self.judged(id))
        })
    }

    /// [`Self::wants_session`] once its worker, which failed or was stopped, runs again: then its
    /// workspace is there too, and every mark of the worker goes.
    pub fn wants_session_again(&self, id: &str) -> bool {
        self.board.item(id).is_some_and(|item| {
            let holds = item.open().is_some_and(Open::holds_slot);
            holds && needs_worker(item, self.judged(id))
        })
    }

    /// Whether the item `id` asks for the pod of its worker, or would once that runs again: then the
    /// board brings it back, with its slot (#2968, plan *Design* 3).
    pub fn brings_back(&self, id: &str) -> bool {
        let Some(at) = self.board.items.iter().position(|i| i.id == id) else {
            return false;
        };
        let mut board = self.board.clone();
        if let Some(open) = board.items[at].open_mut() {
            open.blocks.remove(&BlockCause::WorkerFailed);
            if !open.blocks.is_empty() {
                return false;
            }
            // It waits for its slot again once its worker is no longer dead (#2904).
            if open.slot == Slot::Released {
                open.slot = Slot::AfterHold { since: open.since };
            }
        }
        if let Some(rooms) = &mut board.rooms {
            rooms.gone.insert(id.to_owned());
            rooms.gave_up.remove(id);
        }
        asks_for_pod(&board, &board.items[at])
    }

    /// How the last report of the item `id` stands.
    pub fn judged(&self, id: &str) -> Judged {
        self.judged.get(id).copied().unwrap_or_default()
    }

    /// The latest pull requests of the item `id`.
    pub fn reports(&self, id: &str) -> &[PrReport] {
        self.reports.get(id).map_or(&[], Vec::as_slice)
    }

    /// Since when `cause` blocks the item `id`, Unix seconds.
    pub fn blocked_since(&self, id: &str, cause: BlockCause) -> i64 {
        let key = (id.to_owned(), cause);
        self.block_since.get(&key).copied().unwrap_or(0)
    }

    /// The limits and rules of the project of `t`.
    pub fn limits_of(&self, t: &StoredTask) -> micold_core::coordination::board::Limits {
        let limits = self.board.limits.get(&t.task.project);
        limits.cloned().unwrap_or_default()
    }

    pub(crate) fn item_mut(&mut self, id: &str) -> Option<&mut Item> {
        self.board.items.iter_mut().find(|i| i.id == id)
    }

    /// Puts the open item `id` into `phase` because of `cause`.
    pub fn enter(&mut self, id: &str, phase: Phase, cause: MoveCause, now: i64) {
        let Some(item) = self.item_mut(id) else {
            return;
        };
        let Some(from) = item.phase() else {
            return;
        };
        item.enter(phase, now);
        self.moves.push(Change::Moved {
            item: id.to_owned(),
            from,
            to: phase,
            cause,
        });
    }

    /// Takes the project mark from `id` when `selection` holds its project again: the start that asks
    /// judges the selection it read.
    pub fn reselected(&mut self, id: &str, selection: &[String]) {
        if let Some(item) = self.item_mut(id) {
            if selection.contains(&item.project) {
                if let ItemState::Open(open) = &mut item.state {
                    open.blocks.remove(&BlockCause::ProjectUnselected);
                }
            }
        }
    }

    /// Ends the open item `id` because of `cause`.
    pub fn end(&mut self, id: &str, ending: Ending, cause: MoveCause) {
        let Some(item) = self.item_mut(id) else {
            return;
        };
        let Some(from) = item.phase() else {
            return;
        };
        item.state = ItemState::Ended(ending);
        self.moves.push(Change::Ended {
            item: id.to_owned(),
            from,
            ending,
            cause,
        });
    }

    /// Makes the item `id` come after `after`, or after none (FR-017).
    pub fn set_after(&mut self, id: &str, after: Option<&str>) {
        let after = after.map(str::to_owned);
        if let Some(item) = self.item_mut(id) {
            item.after.clone_from(&after);
        }
        if let Some(t) = self.tasks.iter_mut().find(|t| t.task.id == id) {
            t.task.after = after;
        }
    }

    /// Records the plan of the item `id` (FR-021).
    pub fn record_plan(&mut self, id: &str, body: &str) {
        let facts = self.facts.entry(id.to_owned()).or_default();
        (facts.plan, facts.plan_invalid) = (true, false);
        if let Some(t) = self.tasks.iter_mut().find(|t| t.task.id == id) {
            t.plan_invalid = None;
        }
        self.plan_write = Some((id.to_owned(), body.to_owned()));
    }

    /// Records that the pull requests of the item `id` were reported at `at` (Unix milliseconds).
    /// Refused with what is still wrong when the reads made since show only what its worker knows
    /// (FR-018); the item keeps the report it had.
    /// Keeps the handoff report of the worker of the open item `id`, given in the phase it is in.
    pub fn hand_off(&mut self, id: &str, report: Handoff) {
        let Some(phase) = self.board.item(id).and_then(Item::phase) else {
            return;
        };
        self.facts.entry(id.to_owned()).or_default().handoff = Some(report.clone());
        if let Some(t) = self.tasks.iter_mut().find(|t| t.task.id == id) {
            t.handoff = Some(HandoffGiven { phase, report });
        }
    }

    pub fn report(&mut self, id: &str, at: i64) -> Result<(), Trouble> {
        let held = self.facts.get(id).and_then(|f| f.reported_at);
        self.set_reported(id, Some(at));
        let facts = self.facts.get(id).cloned().unwrap_or_default();
        let seen = self
            .board
            .item(id)
            .and_then(|item| observe(&self.board, item, &facts));
        let still = |s: &Judged| matches!(s, Judged::StillFailed | Judged::StillConflicts);
        if seen.is_some_and(|s| still(&s.judged)) {
            self.set_reported(id, held);
            return Err(self.trouble_left(id));
        }
        Ok(())
    }

    /// Keeps `flow` as that of the start of `id`, stored with the claim or not at all (#3060, FR-015).
    pub fn fix_flow(&mut self, id: &str, flow: FixedFlow) {
        self.flow_write = Some((id.to_owned(), flow));
    }

    /// The failed checks and conflicts of the item `id` as they were read last. A conflict its worker
    /// knows of counts while GitHub computes it anew. While the user decides first (#3072), only what
    /// was handed over before counts.
    pub fn trouble_left(&self, id: &str) -> Trouble {
        let task = self.task(id);
        let ask_first = task.is_some_and(|t| !self.auto_fix_of(t).in_force);
        // Not that of the facts: a step changes the evidence of the task alone.
        let evidence = task.map(|t| &t.evidence);
        let one = |pr: PrFacts| {
            let knows_checks = evidence.is_some_and(|e| e.has_checks(&pr));
            let knows_conflict = evidence.is_some_and(|e| e.has_conflict(&pr));
            let failed = pr.ci == Ci::Failing && (knows_checks || !ask_first);
            let conflict = if ask_first || pr.conflict_unknown {
                knows_conflict && (pr.conflict || pr.conflict_unknown)
            } else {
                pr.conflict
            };
            let trouble = |pr: PrFacts| PrTrouble {
                head: pr.head,
                checks: if failed { pr.checks } else { vec![] },
                checks_key: failed.then_some(pr.checks_key),
                conflict,
                base: pr.base,
            };
            (failed || conflict).then(|| (pr.key(), trouble(pr)))
        };
        let open = |pr: &PrFacts| pr.state == PrState::Open;
        Trouble(
            self.pulls(id)
                .into_iter()
                .filter(open)
                .filter_map(one)
                .collect(),
        )
    }

    fn set_reported(&mut self, id: &str, at: Option<i64>) {
        self.facts.entry(id.to_owned()).or_default().reported_at = at;
        if let Some(t) = self.tasks.iter_mut().find(|t| t.task.id == id) {
            t.reported_at = at;
        }
    }

    /// Records why the plan of the item `id` does not hold: it goes back to PLAN.
    pub fn drop_plan(&mut self, id: &str, reason: &str) {
        self.facts.entry(id.to_owned()).or_default().plan_invalid = true;
        if let Some(t) = self.tasks.iter_mut().find(|t| t.task.id == id) {
            t.plan_invalid = Some(reason.to_owned());
        }
    }

    /// Puts the item `id` back into TODO, as its worker says that `missing` keeps it from being planned
    /// (#3060 FR-013): that worker is done with, and nothing starts the item before its coordinator or a
    /// person acts, not as first either.
    pub fn not_ready(&mut self, id: &str, missing: Vec<String>, now: i64) {
        self.enter(id, Phase::Todo, MoveCause::NotReady, now);
        if let Some(item) = self.item_mut(id) {
            (item.first, item.start) = (None, StartState::Failed);
        }
        let facts = self.facts.entry(id.to_owned()).or_default();
        // What is known of the item without the worker that it had.
        *facts = Facts {
            no_unit: true,
            approval_off: facts.approval_off,
            coordinator_removed: facts.coordinator_removed,
            project_unselected: facts.project_unselected,
            project_removed: facts.project_removed,
            decisions: std::mem::take(&mut facts.decisions),
            ..Facts::default()
        };
        if let Some(t) = self.tasks.iter_mut().find(|t| t.task.id == id) {
            self.closed_units.extend(t.unit.clone());
            starts_anew(t);
            t.held = true;
            t.flow_refusal = Some(FlowRefusal::NotReady { missing });
        }
    }

    /// Marks the item `id` as one that skips PLAN.
    pub fn set_fast_path(&mut self, id: &str, fast: bool) {
        if let Some(t) = self.tasks.iter_mut().find(|t| t.task.id == id) {
            t.fast_path = fast;
        }
        if let Some(item) = self.item_mut(id) {
            item.fast_path = fast;
        }
    }

    /// Puts the auto-fix value in force of each item, its record of trouble and `now` into its facts: a
    /// change of the caller may have set another value or answered the question (#3072).
    fn refresh_facts(&mut self, now: i64) {
        for t in &self.tasks {
            if let Some(facts) = self.facts.get_mut(&t.task.id) {
                let coordinator = self.settings.get(&t.task.coordinator);
                let own = coordinator.and_then(|own| own.auto_fix);
                facts.ask_first = !fixes_itself(t.auto_fix, own);
                facts.trouble.clone_from(&t.trouble);
                facts.now = now;
            }
        }
    }

    /// Observes every item, then settles the board. The changes, those of the caller first.
    fn step(&mut self, reads: Reads<'_>) -> Vec<Change> {
        let mut changes = std::mem::take(&mut self.moves);
        self.refresh_approvals();
        self.end_auto(reads.now);
        self.refresh_facts(reads.now);
        self.end_refusals();
        for id in std::mem::take(&mut self.let_go) {
            // Its mark holds while it has bounces (FR-035).
            if let Some(item) = self.item_mut(&id) {
                item.bounces = 0;
            }
        }
        let ids: Vec<String> = self.board.items.iter().map(|i| i.id.clone()).collect();
        let mut found = BTreeMap::new();
        // Endings first: the marks of a dependent read them.
        for only_endings in [true, false] {
            for id in &ids {
                let mut facts = self.facts.get(id).cloned().unwrap_or_default();
                let note = self.task(id).and_then(|t| t.hold_note.as_ref());
                facts.resuming = note.is_some_and(|n| n.untold().is_some());
                let Some(item) = self.board.item(id) else {
                    continue;
                };
                let Some(mut seen) = observe(&self.board, item, &facts) else {
                    continue;
                };
                if only_endings && seen.ending.is_none() {
                    continue;
                }
                let held = item.open().map(|o| (o.phase, o.blocks.clone()));
                if let Some((Phase::Todo, blocks)) = held {
                    let mut keep = |cause| {
                        if blocks.contains(&cause) {
                            seen.blocks.insert(cause);
                        }
                    };
                    if !reads.selections.contains_key(&item.coordinator) {
                        keep(BlockCause::ProjectUnselected);
                    }
                    if reads.registry.is_none() {
                        keep(BlockCause::ProjectRemoved);
                    }
                }
                if let Some(cause) = seen.void {
                    self.void(id, cause, reads.now);
                }
                self.checks.insert(id.clone(), seen.checks);
                self.judged.insert(id.clone(), seen.judged);
                if let Some(end) = seen.hold_ended {
                    self.hold_ends.insert(id.clone(), end);
                }
                if let Some(t) = self.tasks.iter_mut().find(|t| t.task.id == *id) {
                    t.evidence.forget(&seen.forget);
                    t.evidence.add(seen.tell_conflict.clone());
                    t.trouble.clone_from(&seen.record);
                }
                if !seen.part.is_empty() {
                    self.hand_part(id, &seen.part, reads.now);
                }
                found.insert(id.clone(), (seen.evidence.clone(), seen.given.clone()));
                let change = absorb(&mut self.board, id, &seen, reads.now);
                // HANDOFF is entered at once, not by `settle` (#3159).
                if let Some(Change::Moved { to, cause, .. }) = &change {
                    let (evidence, given) = found.remove(id).unwrap_or_default();
                    self.moved(id, *to, *cause, evidence, given);
                }
                changes.extend(change);
            }
        }
        let settled = settle(&mut self.board, reads.now);
        for change in &settled {
            if let Change::Moved {
                item, to, cause, ..
            } = change
            {
                let (evidence, given) = found.remove(item).unwrap_or_default();
                self.moved(item, *to, *cause, evidence, given);
            }
        }
        changes.extend(settled);
        for change in &changes {
            if let Change::Moved { item, cause, .. } | Change::Ended { item, cause, .. } = change {
                self.left_review(item, *cause, reads.now);
            }
        }
        // What moved to TODO or ended has no refusal any more.
        self.end_refusals();
        if reads.fresh {
            self.pods_wanted(reads.now);
        }
        changes
    }

    /// The pull requests `merged` of the item `id` are over with more to follow (#2814 FR-039): it is
    /// reported no more, the rules read them no more, and what decided their merge is carried out.
    fn hand_part(&mut self, id: &str, merged: &[String], now: i64) {
        let handed = Evidence::earlier_part(merged);
        if let Some(t) = self.tasks.iter_mut().find(|t| t.task.id == id) {
            t.follow.hand(merged, now);
            t.evidence.add(handed.clone());
            t.reported_at = None;
            (t.trouble.returned, t.trouble.told) = (None, None);
        }
        if let Some(facts) = self.facts.get_mut(id) {
            (facts.more_follows, facts.reported_at) = (false, None);
            facts.evidence.add(handed);
        }
        self.edit_decision(id, |d| d.finished_at = Some(now));
    }

    /// What this run decided about the workers without a pod (#2968, data-model.md *State table*): one
    /// that was given its place comes back, and one whose item lacks nothing but the place keeps the next
    /// one from new starts. A user's **Start session** is its driver's.
    fn pods_wanted(&mut self, now: i64) {
        let Some(rooms) = &self.board.rooms else {
            return;
        };
        for row in &self.workers {
            let is_boards = row.pod == PodAt::Away && !row.by_hand && row.over.is_none();
            let task = self
                .tasks
                .iter()
                .find(|t| is_boards && t.is_open() && t.unit.as_deref() == Some(row.unit.as_str()));
            let Some(item) = task.and_then(|t| self.board.item(&t.task.id)) else {
                continue;
            };
            let new = if rooms.brought.contains(&item.id) {
                row.admitted_by_board(now)
            } else {
                let waits = lacks_pod_only(&self.board, item);
                WorkerRecord {
                    wanted_since: row.wanted_since.or(Some(now)).filter(|_| waits),
                    ..row.clone()
                }
            };
            if new != *row {
                self.pods.push(PodWrite::put(row, new));
            }
        }
    }

    /// Keeps what a move of the rules rests on: the evidence, so that it returns the item once, and
    /// what failed. Work that goes back is reported, and a plan that does not hold recorded, again.
    fn moved(&mut self, id: &str, to: Phase, cause: MoveCause, evidence: Evidence, given: Given) {
        let failing = self.reports(id).iter().filter(|r| r.failing);
        let failing: Vec<Failure> = failing.map(|r| r.failure.clone()).collect();
        let max = self
            .board
            .item(id)
            .and_then(|i| self.board.limits.get(&i.project))
            .map_or(0, |l| usize::try_from(l.max_ci_bounces).unwrap_or(0));
        let note = self.decision(id).and_then(|d| d.note.clone());
        let Some(t) = self.tasks.iter_mut().find(|t| t.task.id == id) else {
            return;
        };
        let counted = given.by.is_none();
        t.trouble.moved(to, cause, given);
        if cause == MoveCause::RejectedToTodo {
            starts_anew(t);
            t.attempt += 1;
            t.reject_note = note;
            return;
        }
        t.evidence.add(evidence);
        // Each HANDOFF asks anew.
        if to == Phase::Handoff {
            t.handoff = None;
        }
        // The success it reported before says nothing of the work that is left.
        if cause == MoveCause::WorkLeft {
            t.follow.done_void = true;
        }
        // The user knows of what it went on for (#3072 FR-020).
        if cause == MoveCause::ChecksFailed && counted {
            t.failure_log.extend(failing);
            let over = t.failure_log.len().saturating_sub(max);
            t.failure_log.drain(..over);
        }
        if matches!(to, Phase::Plan | Phase::Implement) && cause.is_return() {
            t.reported_at = None;
        }
        if to == Phase::Plan {
            self.plan_dropped.push(id.to_owned());
        }
    }

    /// Takes the board's items back into the stored tasks; the ids that changed against `before`.
    fn write_back(&mut self, before: &[StoredTask], now: i64) -> Vec<String> {
        let mut changed = Vec::new();
        for (t, old) in self.tasks.iter_mut().zip(before) {
            let id = t.task.id.clone();
            if let Some(item) = self.board.item(&id) {
                if item.state != t.place {
                    t.since = item.open().map_or(now, |o| o.since);
                    t.place = item.state.clone();
                }
                t.bounces = item.bounces;
                t.dead_since = item.dead_since.filter(|_| t.is_open());
                if !t.on_hold() {
                    t.hold = None;
                }
                // One that ended or left by a person's order did not pass `moved`.
                if !t.place_in(Phase::Ci) && !t.place_in(Phase::ReviewShip) {
                    t.trouble.hold = None;
                }
                if !t.is_open() || item.first.is_none() {
                    t.first = None;
                }
                t.review = t.review.tick(item, now);
                if t.review == ReviewClock::default() {
                    t.review_reminded_at = None;
                }
                if t.bounces == 0 {
                    t.failure_log.clear();
                }
            }
            let limits = self.board.limits.get(&t.task.project);
            let reminded = t.review_reminded_at.is_some();
            if limits.is_some_and(|l| t.review.is_due(reminded, l, now)) {
                t.review_reminded_at = Some(now);
            }
            // What a person has to look at waits for the resume (#2956 FR-008).
            let held = t.on_hold();
            let unapproved = self.facts.get(&id).is_some_and(merged_without_approval);
            if old.is_open() && !held && unapproved {
                t.merged_without_approval = true;
            }
            let checked = t.place_in(Phase::Ci) || t.place_in(Phase::ReviewShip);
            if checked && !held && self.checks.get(&id) == Some(&Checks::NoChecks) {
                let since = *t.no_checks_since.get_or_insert(now);
                if now - since >= NO_CHECKS_AFTER_SECS {
                    t.no_checks_told.get_or_insert(now);
                }
            } else {
                (t.no_checks_since, t.no_checks_told) = (None, None);
            }
            let started = !matches!(&t.place, ItemState::Open(o) if o.phase == Phase::Todo);
            if !started {
                t.started_at = None;
            } else if old.place_in(Phase::Todo) && t.is_open() {
                t.started_at = Some(now);
                (t.last_start, t.start_cause, t.told_at) = (None, None, None);
            }
            if t.shown() != old.shown() {
                t.task.version += 1;
                t.updated_at = now;
            }
            t.derive_state();
            if t != old {
                changed.push(id);
            }
        }
        changed
    }
}

/// The tenant's capacity version, and how much of it each coordinator's own failed starts raised.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Capacity {
    version: i64,
    own_failures: BTreeMap<String, i64>,
}

impl Capacity {
    /// The version as `coordinator` counts it: a place that its own failed start gave back is no
    /// news to it, or it would start, fail and be told again without end.
    pub fn of(&self, coordinator: &str) -> i64 {
        self.version - self.own_failures.get(coordinator).copied().unwrap_or(0)
    }
}

/// What a board run did.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Advanced {
    /// The board after it.
    pub after: Loaded,
    /// The moves and endings, each with the number of its `board_moves` row.
    pub moves: Vec<(i64, Change)>,
    /// The marks this run set.
    pub blocked: Vec<(String, BlockCause)>,
    /// The items that go on after the failed checks the user was asked about: by the user's answer, or
    /// by green checks.
    pub let_go: Vec<String>,
    /// The items whose worker is to be told of a conflict during its work (#3072).
    pub conflicts: Vec<String>,
    /// The items whose missing checks are to be told now (FR-018).
    pub no_checks: Vec<String>,
    /// The items that wait in REVIEW/SHIP longer than their project allows (FR-046).
    pub overdue: Vec<String>,
    /// The items a pull request of which was merged past the approval (FR-047).
    pub unapproved: Vec<String>,
    /// The decisions, by id, that this run ended: carried out, or void.
    pub decided: Vec<String>,
    /// The request ids of the questions about failed checks that this run closed unanswered.
    pub questions_closed: Vec<String>,
    /// The messages stored with it, which have no pointer yet.
    pub messages: Vec<StoredMessage>,
    /// Whether anything was stored.
    pub changed: bool,
}

fn bad(reason: String) -> sqlx::Error {
    sqlx::Error::Decode(reason.into())
}

fn json_text<T: serde::Serialize>(value: &T, empty: bool) -> Result<Option<String>, sqlx::Error> {
    (!empty)
        .then(|| serde_json::to_string(value))
        .transpose()
        .map_err(|e| bad(e.to_string()))
}

fn some_json<T: serde::Serialize>(value: Option<&T>) -> Result<Option<String>, sqlx::Error> {
    value.map_or(Ok(None), |v| json_text(v, false))
}

fn known<T>(value: Option<T>, what: &str) -> Result<T, sqlx::Error> {
    value.ok_or_else(|| bad(format!("an unknown {what}")))
}

/// A task's place as its row and its marks store it.
pub(crate) fn place(row: &AnyRow, blocks: BTreeSet<BlockCause>) -> Result<ItemState, sqlx::Error> {
    let phase: String = row.try_get("phase")?;
    if let Some(ending) = Ending::parse(&phase) {
        return Ok(ItemState::Ended(ending));
    }
    let want: Option<String> = row.try_get("want")?;
    let cause: Option<String> = row.try_get("want_cause")?;
    let since: Option<i64> = row.try_get("want_since")?;
    let want = match (want, cause) {
        (Some(to), Some(cause)) => Some(Want {
            to: known(Phase::parse(&to), "phase")?,
            cause: known(MoveCause::parse(&cause), "move cause")?,
            since: since.unwrap_or(0),
        }),
        _ => None,
    };
    let holds = row.try_get::<i64, _>("holds_slot")? != 0;
    let on_hold: Option<i64> = row.try_get("on_hold_at")?;
    let resumed: Option<i64> = row.try_get("resumed_at")?;
    let released = row.try_get::<i64, _>("slot_released")? != 0;
    let slot = match (holds, on_hold, resumed, released) {
        (true, None, None, false) => Slot::Taken,
        (false, None, None, false) => Slot::Paused,
        (false, Some(_), None, false) => Slot::OnHold,
        (false, None, Some(since), false) => Slot::AfterHold { since },
        (false, None, None, true) => Slot::Released,
        _ => {
            return Err(bad(
                "a task on hold, resumed or released with a slot, or two of them".into(),
            ))
        }
    };
    Ok(ItemState::Open(Open {
        phase: known(Phase::parse(&phase), "phase")?,
        since: row.try_get("phase_since")?,
        slot,
        want,
        blocks,
    }))
}

/// `t` as the board's rules read it. `quiet_until` is set while no pod is tried.
fn item_of(t: &StoredTask, quiet_until: Option<i64>) -> Item {
    let no_space = quiet_until.filter(|_| t.last_start == Some(LastStart::NoRoom));
    let start = if t.held || t.last_start == Some(LastStart::Failed) {
        StartState::Failed
    } else {
        no_space.map_or(StartState::Ready, |next_try| StartState::NoSpace {
            next_try,
        })
    };
    Item {
        after: t.task.after.clone(),
        position: t.task.position,
        bounces: t.bounces,
        fast_path: t.fast_path,
        first: t.first.as_ref().map(|f| FirstMark { order: f.order }),
        start,
        machine_wait: t.machine_wait,
        dead_since: t.dead_since,
        ..Item::new(
            &t.task.id,
            &t.task.coordinator,
            &t.task.project,
            t.place.clone(),
        )
    }
}

/// Takes the lock of the board of `tenant`, in the caller's transaction.
pub(crate) async fn lock_board_in(
    conn: &mut AnyConnection,
    tenant: &str,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO board_versions (tenant_id, version) VALUES ($1, 1) \
         ON CONFLICT (tenant_id) DO UPDATE SET version = board_versions.version + 1",
    )
    .bind(tenant.to_owned())
    .execute(conn)
    .await
    .map(|_| ())
}

/// Forgets the last start of `t`: the next one has a branch, a unit and pull requests of its own
/// (research R8).
fn starts_anew(t: &mut StoredTask) {
    t.evidence = Evidence::default();
    t.follow = Follow::default();
    (t.reported_at, t.unit, t.hold_note) = (None, None, None);
    t.handoff = None;
}

/// Whether `t`, which was `old`, goes on after a hold; one that ended leaves its worker alone.
fn goes_on(t: &StoredTask, old: &StoredTask) -> bool {
    old.on_hold() && !t.on_hold() && t.is_open()
}

/// Whether the worker of `t` is to be told to go on, when this change says so (#2904): it runs again
/// after its item gave its slot up. A move tells the worker itself.
fn go_on_note(t: &StoredTask, old: &StoredTask) -> Option<bool> {
    if t.phase_text() != old.phase_text() {
        return Some(false);
    }
    let back = old.released() && !t.released() && !t.on_hold() && t.is_open();
    back.then_some(true)
}

/// How long after a `done` its pull requests may still wait to be linked, in seconds: a call takes no longer.
const LINKED_AFTER: i64 = CALL_LIMIT.as_secs().cast_signed();

/// Whether the pull requests `named` by a success that no link followed are over (#3061): its report was refused for
/// one of them that is only monitored and by now merged or closed, or that is `not_own`, and none of the others is known
/// to be open. Of one that is not known it is asked only once it is `settled` that no link follows; a `not_own` one
/// waits as long for the right one.
fn are_over<'a>(
    named: impl Iterator<Item = &'a PrRef>,
    in_earlier_part: impl Fn(&str) -> bool,
    watched: Option<&BTreeMap<PrKey, bool>>,
    not_own: &BTreeSet<String>,
    settled: bool,
) -> bool {
    let mut over = false;
    for pr in named {
        let key = (pr.repository.clone(), pr.number);
        let text = pr_text(&key);
        if in_earlier_part(&text) {
            continue;
        }
        match watched.and_then(|watched| watched.get(&key)) {
            Some(false) => over = true,
            None if settled => over |= not_own.contains(&text),
            Some(true) | None => return false,
        }
    }
    over
}

/// The machine of `unit`, which has no pod of its own.
fn machine_of(unit: &StoredUnit, daemons: Option<&DaemonLooks>) -> Machine {
    match daemons {
        Some(looks) if looks.away.contains(&unit.daemon) => Machine::Away {
            parked: unit.is_parked(),
        },
        Some(looks) if looks.online.contains(&unit.daemon) => Machine::Answers,
        _ => Machine::Unknown,
    }
}

impl SqlQueueStore {
    /// What the worker of `unit` says about the pull requests that follow (#2814 FR-039): `more` of a
    /// report, or with none a successful `done`.
    pub(crate) fn said_follows(&self, unit: &str, more: Option<bool>) -> Result<(), StoreError> {
        let Some(task) = self.of_unit(unit)? else {
            return Ok(());
        };
        self.edit_follow(&task.task.id, |follow| match more {
            Some(more) => follow.say(more),
            None => follow.done(),
        })
    }

    /// The latest `done` of the worker of `unit` names `not_own`, which are not its task's (#3061).
    pub(crate) fn said_not_own(
        &self,
        unit: &str,
        not_own: BTreeSet<String>,
    ) -> Result<(), StoreError> {
        let Some(task) = self.of_unit(unit)? else {
            return Ok(());
        };
        self.edit_follow(&task.task.id, |follow| follow.not_own = not_own)
    }

    /// The worker of the task `id` reported the pull request `key` (FR-039).
    pub(crate) fn reported_pr(&self, id: &str, key: &str) -> Result<(), StoreError> {
        self.edit_follow(id, |follow| follow.report(key))
    }

    /// Takes back what a refused report of the worker of the task `id` said of what follows, unless a
    /// part was handed back meanwhile.
    pub(crate) fn unsaid(&self, id: &str, before: &Follow) -> Result<(), StoreError> {
        self.edit_follow(id, |follow| {
            if follow.parts == before.parts {
                (follow.more, follow.done_void) = (before.more, before.done_void);
            }
        })
    }

    /// The worker of the task `id` was told of its last part by the message after a resume.
    pub(crate) fn part_told(&self, id: &str) -> Result<(), StoreError> {
        self.edit_follow(id, |follow| follow.merged.clear())
    }

    /// Under the board's lock, as a run writes it too.
    fn edit_follow(&self, id: &str, edit: impl FnOnce(&mut Follow)) -> Result<(), StoreError> {
        self.db.run(async {
            let mut tx = self.db.begin_write().await?;
            lock_board_in(&mut tx, &self.tenant()).await?;
            let read = "SELECT follow FROM queue_tasks WHERE tenant_id = $1 AND id = $2";
            let row = sqlx::query(read)
                .bind(self.tenant())
                .bind(id.to_owned())
                .fetch_optional(&mut *tx)
                .await?;
            let Some(row) = row else {
                return Ok(());
            };
            let stored: Option<String> = row.try_get("follow")?;
            let before: Follow = stored
                .map(|text| serde_json::from_str(&text).map_err(|e| bad(e.to_string())))
                .transpose()?
                .unwrap_or_default();
            let mut follow = before.clone();
            edit(&mut follow);
            if follow == before {
                return Ok(());
            }
            sqlx::query("UPDATE queue_tasks SET follow = $3 WHERE tenant_id = $1 AND id = $2")
                .bind(self.tenant())
                .bind(id.to_owned())
                .bind(json_text(&follow, follow == Follow::default())?)
                .execute(&mut *tx)
                .await?;
            tx.commit().await
        })
    }

    /// The defaults of the install (`[kanban]`), for every project without its own.
    pub fn set_kanban(&self, defaults: KanbanDefaults) {
        *self
            .kanban
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = defaults;
    }

    /// The defaults of the install.
    pub fn kanban(&self) -> KanbanDefaults {
        self.kanban
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    /// Every item's marks.
    pub(crate) async fn blocks_in(
        &self,
        read: &mut Reading<'_>,
    ) -> Result<BTreeMap<String, BTreeSet<BlockCause>>, sqlx::Error> {
        let mut blocks: BTreeMap<String, BTreeSet<BlockCause>> = BTreeMap::new();
        for (task, cause) in self.block_since_in(read).await?.into_keys() {
            blocks.entry(task).or_default().insert(cause);
        }
        Ok(blocks)
    }

    async fn block_since_in(
        &self,
        read: &mut Reading<'_>,
    ) -> Result<BTreeMap<(String, BlockCause), i64>, sqlx::Error> {
        let query = Keyed {
            select: "SELECT task_id, cause, since FROM task_blocks WHERE tenant_id = $1",
            key: "task_id",
            column: "task_id",
            group: "",
            order: &[],
        };
        read.keyed(&query, &[&self.tenant()])
            .await?
            .iter()
            .map(|row| {
                let cause: String = row.try_get("cause")?;
                let cause = known(BlockCause::parse(&cause), "block cause")?;
                Ok(((row.try_get("task_id")?, cause), row.try_get("since")?))
            })
            .collect()
    }

    /// The items marked for their failed checks whose question the user answered.
    async fn let_go_in(
        &self,
        conn: &mut AnyConnection,
        marked: Vec<String>,
    ) -> Result<BTreeSet<String>, sqlx::Error> {
        let mut let_go = BTreeSet::new();
        for task in marked {
            let seq: Option<i64> = sqlx::query_scalar(
                "SELECT MAX(seq) FROM board_moves WHERE tenant_id = $1 AND task_id = $2 \
                 AND to_phase = 'implement'",
            )
            .bind(self.tenant())
            .bind(task.clone())
            .fetch_one(&mut *conn)
            .await?;
            let answered: i64 = sqlx::query_scalar(
                "SELECT COUNT(*) FROM messages m JOIN message_state s \
                 ON s.tenant_id = m.tenant_id AND s.message_id = m.id \
                 WHERE m.tenant_id = $1 AND m.request_id = $2 AND m.event_type = $3 \
                 AND s.answered_by IS NOT NULL",
            )
            .bind(self.tenant())
            .bind(bounce_request(&task, seq.unwrap_or(0)))
            .bind(BOUNCE_QUESTION)
            .fetch_one(&mut *conn)
            .await?;
            if answered > 0 {
                let_go.insert(task);
            }
        }
        Ok(let_go)
    }

    /// Closes the question to the user about the failed checks of `task` when nobody answered it: its
    /// mark is gone, so nothing waits for it (BUG-2936). The request ids of what it closed.
    async fn dismiss_bounce_question(
        &self,
        conn: &mut AnyConnection,
        task: &str,
        now: i64,
    ) -> Result<Vec<String>, sqlx::Error> {
        let open: Vec<String> = sqlx::query_scalar(
            "SELECT m.request_id FROM messages m JOIN message_state s \
             ON s.tenant_id = m.tenant_id AND s.message_id = m.id \
             WHERE m.tenant_id = $1 AND m.event_type = $3 AND m.request_id LIKE $2 \
             AND s.answered_by IS NULL AND s.dismissed_at IS NULL AND s.asker_gone_at IS NULL",
        )
        .bind(self.tenant())
        .bind(format!("{}%", bounce_requests(task)))
        .bind(BOUNCE_QUESTION)
        .fetch_all(&mut *conn)
        .await?;
        if open.is_empty() {
            return Ok(open);
        }
        sqlx::query(
            "UPDATE message_state SET dismissed_at = $3 WHERE tenant_id = $1 \
             AND answered_by IS NULL AND dismissed_at IS NULL AND asker_gone_at IS NULL \
             AND message_id IN (SELECT id FROM messages WHERE tenant_id = $1 \
             AND event_type = $4 AND request_id LIKE $2)",
        )
        .bind(self.tenant())
        .bind(format!("{}%", bounce_requests(task)))
        .bind(now)
        .bind(BOUNCE_QUESTION)
        .execute(conn)
        .await?;
        Ok(open)
    }

    /// The request ids of the questions about failed checks that were closed unanswered at `since`
    /// (Unix seconds) or later: at boot their coordinators are told again.
    pub fn bounce_questions_closed(&self, since: i64) -> Result<Vec<String>, StoreError> {
        self.db.run(async {
            sqlx::query_scalar(
                "SELECT m.request_id FROM messages m JOIN message_state s \
                 ON s.tenant_id = m.tenant_id AND s.message_id = m.id \
                 WHERE m.tenant_id = $1 AND m.event_type = $2 AND s.dismissed_at >= $3 \
                 AND s.answered_by IS NULL AND s.asker_gone_at IS NULL ORDER BY m.seq",
            )
            .bind(self.tenant())
            .bind(BOUNCE_QUESTION)
            .bind(since)
            .fetch_all(self.db.pool())
            .await
        })
    }

    async fn load(&self, read: &mut Reading<'_>, reads: Reads<'_>) -> Result<Loaded, sqlx::Error> {
        let block_since = self.block_since_in(&mut *read).await?;
        let mut blocks: BTreeMap<String, BTreeSet<BlockCause>> = BTreeMap::new();
        for (task, cause) in block_since.keys() {
            blocks.entry(task.clone()).or_default().insert(*cause);
        }
        let sql = format!("SELECT {COLUMNS} FROM queue_tasks WHERE tenant_id = $1");
        let query = Keyed {
            select: &sql,
            key: "id",
            column: "id",
            group: "",
            order: &["coordinator_id", "position", "created_at", "id"],
        };
        let mut tasks = Vec::new();
        for row in read.keyed(&query, &[&self.tenant()]).await?.iter() {
            let id: String = row.try_get("id")?;
            let marks = blocks.remove(&id).unwrap_or_default();
            tasks.push(Self::decode(row, marks)?);
        }
        let mut own = super::settings_store::task_rows_in(&mut *read, &self.tenant()).await?;
        for t in &mut tasks {
            let rows = own.remove(&t.task.id).unwrap_or_default();
            let rows = rows.iter().map(|(s, v)| (s.as_str(), v.as_str()));
            let (read, unreadable) = TaskSettings::read(rows);
            for setting in unreadable {
                tracing::warn!(task = %t.task.id, setting, "a stored setting was not read");
            }
            t.settings = read;
        }
        let prs = super::settings_store::task_prs_in(&mut *read, &self.tenant()).await?;
        let (limits, overrides) = self.limits_in(&mut *read, &tasks).await?;
        let mut plans = BTreeMap::new();
        let query = Keyed {
            select: "SELECT task_id, plan_version, recorded_at, posted_version, post_error \
             FROM task_plans WHERE tenant_id = $1",
            key: "task_id",
            column: "task_id",
            group: "",
            order: &[],
        };
        for row in read.keyed(&query, &[&self.tenant()]).await?.iter() {
            let (version, posted): (i64, i64) =
                (row.try_get("plan_version")?, row.try_get("posted_version")?);
            plans.insert(
                row.try_get("task_id")?,
                PlanInfo {
                    recorded_at: row.try_get("recorded_at")?,
                    posted: posted >= version,
                    post_error: row.try_get("post_error")?,
                },
            );
        }
        let settings = self.settings_in(&mut *read).await?;
        let approval = self.approval_in(&mut *read, &settings, &limits).await?;
        let handing_off = super::hand_offs_store::open_in(&mut *read, &self.tenant()).await?;
        let (mut facts, reports) = self
            .facts_in(&mut *read, &tasks, &plans, &handing_off, reads)
            .await?;
        let decisions = self.decisions_in(&mut *read).await?;
        for d in &decisions {
            if let Some(f) = facts.get_mut(&d.task) {
                f.decisions.push(d.decision.clone());
            }
        }
        let marked = |(task, cause): &(String, BlockCause)| {
            (*cause == BlockCause::BounceLimit).then(|| task.clone())
        };
        let marked = block_since.keys().filter_map(marked).collect();
        let let_go = self.let_go_in(read.conn(), marked).await?;
        // A reader has no time of its own.
        let now = if reads.now == 0 {
            super::board::wall_ms() / 1_000
        } else {
            reads.now
        };
        let sql = "SELECT quiet_until FROM room_backoff WHERE tenant_id = $1";
        let quiet_until: Option<i64> = match read.rows(sql, &[&self.tenant()]).await?.first() {
            Some(row) => row.try_get(0)?,
            None => None,
        };
        let quiet_until = quiet_until.filter(|until| *until > now);
        let items: Vec<_> = tasks.iter().map(|t| item_of(t, quiet_until)).collect();
        let rooms = self
            .rooms_in(&mut *read, &tasks, &items, reads, now, quiet_until)
            .await?;
        let (rooms, workers) = rooms.unzip();
        let starts = |t: &StoredTask| t.is_open() && t.unit.is_none() && !t.place_in(Phase::Todo);
        let mut starting = BTreeMap::new();
        if tasks.iter().any(starts) {
            for row in rows_in(&mut *read, &self.tenant()).await? {
                if row.state != WorkerState::Starting {
                    continue;
                }
                if let Some(task) = row.task.clone() {
                    starting.insert(task, row);
                }
            }
        }
        let unstopped = self.unstopped.read();
        let unstopped = unstopped.unwrap_or_else(|e| e.into_inner()).clone();
        let step_reports = reports_in(&mut *read, &self.tenant()).await?;
        let refused = step_reports.values().flat_map(BTreeMap::values);
        let prs_over = match refused.into_iter().any(|one| one.refusal.is_some()) {
            true => over_in(&mut *read, &self.tenant()).await?,
            false => BTreeMap::new(),
        };
        let defaults = self.kanban();
        let mut loaded = Loaded {
            auto_start_default: defaults.limits.auto_start,
            step_reports,
            prs_over,
            unstopped,
            starting,
            workers: workers.unwrap_or_default(),
            approval,
            prs,
            settings,
            handing_off,
            let_go,
            block_since,
            board: Board {
                items,
                limits,
                global_cap: defaults.global_cap,
                rooms,
            },
            tasks,
            plans,
            overrides,
            facts,
            reports,
            decisions,
            ..Loaded::default()
        };
        loaded.refresh_facts(now);
        loaded.refresh_approvals();
        Ok(loaded)
    }

    /// Stores whether the worker of `unit` is to be told to go on (#2904).
    async fn note_go_on(
        &self,
        conn: &mut AnyConnection,
        unit: &str,
        due: bool,
    ) -> Result<(), sqlx::Error> {
        let sql =
            "UPDATE units SET go_on_due = $3 WHERE tenant_id = $1 AND id = $2 AND go_on_due <> $3";
        let query = sqlx::query(sql).bind(self.tenant()).bind(unit.to_owned());
        query.bind(i64::from(due)).execute(conn).await?;
        Ok(())
    }

    /// The worker `unit` of a task that goes on after a hold ([`goes_on`]) runs again, parked, whether
    /// it failed or was stopped before (#2956 research R6): the look at the sessions brings it back as any other.
    /// One that was lost with its pod, or whose provisioned daemon is gone, has nothing to go on in and stays stopped
    /// (#2915 FR-024), and so does one whose worktree was deleted, in a pod kept for its work (FR-033).
    async fn revive(
        &self,
        conn: &mut AnyConnection,
        unit: &str,
        now: i64,
    ) -> Result<(), sqlx::Error> {
        sqlx::query(
            "UPDATE units SET state = 'running', parked_at = $3, resume_started_at = NULL, \
             resume_failures = 0, replace_known = NULL, seen_down = 0 \
             WHERE tenant_id = $1 AND id = $2 AND state IN ('failed', 'stopped') \
             AND NOT EXISTS (SELECT 1 FROM units o WHERE o.tenant_id = units.tenant_id \
             AND o.project = units.project AND o.worktree = units.worktree AND o.state = 'running') \
             AND NOT EXISTS (SELECT 1 FROM messages m WHERE m.tenant_id = units.tenant_id \
             AND m.coordinator_id = units.coordinator_id AND m.request_id = $4) \
             AND NOT EXISTS (SELECT 1 FROM worker_pods w WHERE w.tenant_id = units.tenant_id \
             AND w.unit_id = units.id AND w.over IS NOT NULL) \
             AND (units.daemon_id NOT LIKE $5 OR EXISTS (SELECT 1 FROM provisioned_daemons p \
             WHERE p.tenant_id = units.tenant_id AND p.id = units.daemon_id))",
        )
        .bind(self.tenant())
        .bind(unit.to_owned())
        .bind(now)
        .bind(super::worker_pods::lost_key(unit))
        .bind(format!("{PROVISIONED_ID_PREFIX}%"))
        .execute(conn)
        .await?;
        Ok(())
    }

    #[allow(clippy::type_complexity)]
    async fn limits_in(
        &self,
        read: &mut Reading<'_>,
        tasks: &[StoredTask],
    ) -> Result<
        (
            BTreeMap<String, micold_core::coordination::board::Limits>,
            BTreeMap<String, KanbanOverride>,
        ),
        sqlx::Error,
    > {
        let defaults = self.kanban().limits;
        let (mut limits, mut overrides) = (BTreeMap::new(), BTreeMap::new());
        let mut projects = Vec::new();
        let sql = "SELECT identity, kanban FROM project_registry WHERE tenant_id = $1";
        for row in read.rows(sql, &[&self.tenant()]).await?.iter() {
            projects.push((
                row.try_get::<String, _>("identity")?,
                row.try_get::<Option<String>, _>("kanban")?,
            ));
        }
        // A task may outlive its project's row: its board has the defaults.
        let of_tasks: BTreeSet<&str> = tasks.iter().map(|t| t.task.project.as_str()).collect();
        projects.extend(of_tasks.into_iter().map(|p| (p.to_owned(), None)));
        for (identity, stored) in projects {
            let own = stored
                .and_then(|text| serde_json::from_str::<KanbanOverride>(&text).ok())
                .and_then(|own| Some((own.resolve(&defaults).ok()?, own)));
            match own {
                Some((resolved, own)) => {
                    limits.insert(identity.clone(), resolved);
                    overrides.insert(identity, own);
                }
                None => {
                    limits.entry(identity).or_insert_with(|| defaults.clone());
                }
            }
        }
        Ok((limits, overrides))
    }

    /// The facts of every open item.
    async fn facts_in(
        &self,
        read: &mut Reading<'_>,
        tasks: &[StoredTask],
        plans: &BTreeMap<String, PlanInfo>,
        handing_off: &BTreeSet<String>,
        reads: Reads<'_>,
    ) -> Result<(BTreeMap<String, Facts>, BTreeMap<String, Vec<PrReport>>), sqlx::Error> {
        // Only the units of open items: what the others said, and reported, is not read again.
        let open = tasks.iter().filter(|t| t.is_open());
        let open: Vec<&str> = open.filter_map(|t| t.unit.as_deref()).collect();
        // `$2` on: `$1` is the tenant. No unit is `NULL`, which no message is of.
        let places: Vec<String> = (0..open.len()).map(|n| format!("${}", n + 2)).collect();
        let of_open = match places.is_empty() {
            true => "NULL".to_owned(),
            false => places.join(", "),
        };
        let tenant = self.tenant();
        let of_tenant: Vec<&str> = std::iter::once(tenant.as_str()).chain(open).collect();
        let sql = format!(
            "SELECT DISTINCT m.unit_id FROM messages m LEFT JOIN message_state s \
             ON s.tenant_id = m.tenant_id AND s.message_id = m.id \
             WHERE m.tenant_id = $1 AND m.unit_id IN ({of_open}) AND m.kind = 'question' \
             AND m.event_type IS NULL \
             AND s.answered_by IS NULL AND s.dismissed_at IS NULL AND s.asker_gone_at IS NULL"
        );
        let questions: BTreeSet<String> = read
            .rows(&sql, &of_tenant)
            .await?
            .iter()
            .map(|r| r.try_get("unit_id"))
            .collect::<Result<_, _>>()?;
        // What is known of the workers in pods of their own (#2915 FR-024, FR-034).
        let pods = super::worker_pods_store::rows_in(&mut *read, &tenant).await?;
        // The latest `done` of each unit, the pull requests it named, and when it was stored.
        let mut done: BTreeMap<String, (Option<Outcome>, Vec<PrRef>, i64)> = BTreeMap::new();
        let sql = format!(
            "SELECT unit_id, outcome, prs, created_at FROM messages WHERE tenant_id = $1 \
             AND unit_id IN ({of_open}) AND kind = 'done' ORDER BY seq"
        );
        for row in read.rows(&sql, &of_tenant).await?.iter() {
            let outcome: Option<String> = row.try_get("outcome")?;
            let prs: Option<String> = row.try_get("prs")?;
            let prs = prs.map(|prs| serde_json::from_str(&prs)).transpose();
            done.insert(
                row.try_get("unit_id")?,
                (
                    outcome.as_deref().and_then(Outcome::parse),
                    prs.map_err(|e| sqlx::Error::Decode(e.into()))?
                        .unwrap_or_default(),
                    row.try_get("created_at")?,
                ),
            );
        }
        // Oldest monitor first: a pull request watched again has its newest record.
        let mut prs: BTreeMap<String, BTreeMap<(String, u64), PrFacts>> = BTreeMap::new();
        // Those that are only monitored, by unit: whether each is open.
        let mut watched: BTreeMap<String, BTreeMap<PrKey, bool>> = BTreeMap::new();
        // By unit and repository, the one with the highest number.
        let mut reports: BTreeMap<String, BTreeMap<String, (u64, PrReport)>> = BTreeMap::new();
        let query = Keyed {
            select:
            "SELECT u.unit_id, m.repository, m.number, m.state, m.ci, m.ci_reason, m.facts_at, \
             m.head_sha, m.check_details, m.checks_at, m.changes_review, m.mergeable, \
             m.merge_state, m.draft, m.review_required, m.base, m.checks_unfinished, \
             u.only_monitored, u.monitor_id, m.created_at, m.version FROM pr_monitor_units u JOIN pr_monitors m \
             ON m.tenant_id = u.tenant_id AND m.id = u.monitor_id \
             WHERE u.tenant_id = $1",
            key: "u.monitor_id",
            column: "monitor_id",
            group: "",
            order: &["created_at", "version"],
        };

        for row in read.keyed(&query, &[&tenant]).await?.iter() {
            let (state, ci): (String, String) = (row.try_get("state")?, row.try_get("ci")?);
            let reason: Option<String> = row.try_get("ci_reason")?;
            let details = crate::coordination::pr_monitors_store::details_of(row)?;
            let unit: String = row.try_get("unit_id")?;
            let pr = PrFacts {
                repository: row.try_get("repository")?,
                number: u64::try_from(row.try_get::<i64, _>("number")?).unwrap_or(0),
                state: known(PrState::parse(&state), "pull request state")?,
                ci: known(Ci::parse(&ci), "check state")?,
                reason: reason.as_deref().and_then(CiReason::parse),
                facts_at: row.try_get("facts_at")?,
                head: row
                    .try_get::<Option<String>, _>("head_sha")?
                    .unwrap_or_default(),
                checks_key: details.checks_key,
                checks: details.checks.clone(),
                checks_unfinished: details.checks_unfinished,
                changes_review: details.changes_review.as_ref().map(|r| r.id.clone()),
                conflict: details.mergeable == Mergeable::Conflicting,
                conflict_unknown: details.mergeable == Mergeable::Unknown,
                base: details.base.clone(),
                behind: details.merge_state == "behind",
                draft: details.draft,
                review_required: details.review_required,
                rule_blocks: details.merge_state == "blocked",
                // Only what is known to allow or to forbid a merge counts. `dirty` is a conflict.
                rules_unknown: match details.merge_state.as_str() {
                    "clean" | "unstable" | "has_hooks" | "blocked" | "behind" => false,
                    "draft" => !details.draft,
                    _ => true,
                },
                merged_head: None,
            };
            let open = pr.state == PrState::Open;
            if row.try_get::<i64, _>("only_monitored")? != 0 {
                let of = watched.entry(unit).or_default();
                of.insert((pr.repository, pr.number), open);
                continue;
            }
            let report = PrReport {
                failing: open && pr.ci == Ci::Failing,
                review: details.changes_review.filter(|_| open),
                base: details.base,
                behind: open && pr.behind,
                failure: Failure {
                    pr: pr.key(),
                    head: pr.head.clone(),
                    checks: details.checks,
                },
            };
            let read = reports.entry(unit.clone()).or_default();
            if read
                .get(&pr.repository)
                .is_none_or(|(n, _)| *n <= pr.number)
            {
                read.insert(pr.repository.clone(), (pr.number, report));
            }
            prs.entry(unit)
                .or_default()
                .insert((pr.repository.clone(), pr.number), pr);
        }
        // Only a task with a flow has a hand-off (#3060).
        let query = Keyed {
            select: "SELECT task_id FROM task_flows WHERE tenant_id = $1",
            key: "task_id",
            column: "task_id",
            group: "",
            order: &[],
        };
        let with_flow: BTreeSet<String> = read
            .keyed(&query, &[&tenant])
            .await?
            .iter()
            .map(|row| row.try_get(0))
            .collect::<Result<_, _>>()?;
        let (mut facts, mut of_task) = (BTreeMap::new(), BTreeMap::new());
        for t in tasks.iter().filter(|t| t.is_open()) {
            let selection = reads.selections.get(&t.task.coordinator);
            let mut f = Facts {
                // A plan of an earlier start is kept for the worker of the next one, who records its own.
                plan: plans.get(&t.task.id).is_some_and(|p| {
                    t.attempt == 1 || t.started_at.is_some_and(|at| p.recorded_at >= at)
                }),
                reported_at: t.reported_at,
                evidence: t.evidence.clone(),
                handoff: t
                    .handoff
                    .as_ref()
                    .filter(|given| t.place_in(given.phase))
                    .map(|given| given.report.clone()),
                hands_off: with_flow.contains(&t.task.id),
                handoff_over: !handing_off.contains(&t.task.id),
                trouble: t.trouble.clone(),
                plan_invalid: t.plan_invalid.is_some(),
                more_follows: t.follow.more,
                no_unit: t.unit.is_none(),
                coordinator_removed: reads.removed == Some(t.task.coordinator.as_str()),
                project_unselected: selection.is_some_and(|s| !s.contains(&t.task.project)),
                project_removed: reads
                    .registry
                    .is_some_and(|known| !known.contains(&t.task.project)),
                ..Facts::default()
            };
            if let Some(unit) = &t.unit {
                f.open_question = questions.contains(unit);
                if let Some(read) = reports.remove(unit) {
                    let read = read.into_values().map(|(_, r)| r).collect();
                    of_task.insert(t.task.id.clone(), read);
                }
                f.prs = prs
                    .get(unit)
                    .map(|p| p.values().cloned().collect())
                    .unwrap_or_default();
                let stored = reads.units.iter().find(|u| u.record.id.as_str() == unit);
                f.worker = match stored.map(|u| u.record.state) {
                    None | Some(UnitState::Running) => Worker::Running,
                    Some(UnitState::Done) => Worker::Closed,
                    Some(UnitState::Stopped) => Worker::Stopped,
                    Some(UnitState::Failed) => Worker::Failed,
                };
                let pod = pods.iter().find(|row| row.unit == *unit);
                f.waits_for_room = pod
                    .filter(|row| row.waits_for_room())
                    .map(|row| row.cause_detail.clone().unwrap_or_default());
                f.machine = match pod {
                    Some(row) if row.state == WorkerState::Unreachable => {
                        if f.waits_for_room.is_none() {
                            Machine::Unreachable
                        } else {
                            Machine::Answers
                        }
                    }
                    Some(_) => Machine::Answers,
                    None => stored.map_or(Machine::Unknown, |u| machine_of(u, reads.daemons)),
                };
                // A pod that was given back returns once its task asks for it (#2968): without a mark
                // its worker is not dead.
                f.back = reads.back.is_some_and(|back| back.contains(unit))
                    || pod.is_some_and(WorkerRecord::is_without_pod);
                let lost = pod.is_some_and(|row| row.is_lost());
                let lost = lost
                    || reads.lost.map_or_else(
                        || t.blocks().contains(&BlockCause::WorkspaceLost),
                        |lost| lost.contains(unit),
                    );
                if lost && f.worker != Worker::Closed {
                    f.worker = Worker::WorkspaceLost;
                }
                if let Some((outcome, named, at)) = done.get(unit) {
                    // A `done` with pull requests whose links are not stored yet is not one
                    // without: the item would end before they are. Linking stores `reported_at`
                    // (milliseconds) when it is over, linked or not.
                    let linked = t.reported_at.is_some_and(|r| r >= at.saturating_mul(1000));
                    // Those of earlier parts are not the ones it names.
                    let mut known = f.prs.iter().map(PrFacts::key);
                    let none = known.all(|key| t.evidence.in_earlier_part(&key));
                    // One whose report was refused is linked by none: once it is over nothing waits for it.
                    let linking = !named.is_empty()
                        && none
                        && f.worker == Worker::Running
                        && !linked
                        && !are_over(
                            named.iter().filter(|pr| pr.project == t.task.project),
                            |key| t.evidence.in_earlier_part(key),
                            watched.get(unit),
                            &t.follow.not_own,
                            reads.now.saturating_sub(*at) > LINKED_AFTER,
                        );
                    // A success from before the worker said that more follows counts no more.
                    let void = t.follow.done_void && *outcome == Some(Outcome::Succeeded);
                    f.done = outcome.filter(|_| !linking && !void);
                }
            }
            facts.insert(t.task.id.clone(), f);
        }
        // A session that takes over the hand-off of one that is Done is told of them (#3060).
        let is_done = |t: &&StoredTask| t.place == ItemState::Ended(Ending::Done);
        for t in tasks.iter().filter(is_done) {
            let read = t.unit.as_ref().and_then(|unit| reports.remove(unit));
            if let Some(read) = read {
                let read = read.into_values().map(|(_, r)| r).collect();
                of_task.insert(t.task.id.clone(), read);
            }
        }
        Ok((facts, of_task))
    }

    /// The board as stored, for readers.
    pub fn board(&self, units: &[StoredUnit]) -> Result<Loaded, StoreError> {
        self.board_as(units, true)
    }

    /// [`Self::board`] with every row asked of the database: for the answer to one call, which is to
    /// fail when its tables cannot be read, whatever was kept of them.
    pub(crate) fn board_unkept(&self, units: &[StoredUnit]) -> Result<Loaded, StoreError> {
        self.board_as(units, false)
    }

    fn board_as(&self, units: &[StoredUnit], kept: bool) -> Result<Loaded, StoreError> {
        let reads = Reads {
            units,
            selections: &BTreeMap::new(),
            registry: None,
            removed: None,
            lost: None,
            back: None,
            daemons: None,
            fresh: false,
            now: 0,
        };
        self.db.run(async {
            // One moment for every table: an item is never read before a move and its decision after.
            let mut tx = self.db.begin_read().await?;
            let mut read = match kept {
                true => Reading::cached(&self.db, &mut tx).await?,
                false => Reading::fresh(&self.db, &mut tx),
            };
            let mut loaded = self.load(&mut read, reads).await?;
            loaded.end_refusals();
            for item in &loaded.board.items {
                let facts = loaded.facts.get(&item.id).cloned().unwrap_or_default();
                if let Some(seen) = observe(&loaded.board, item, &facts) {
                    loaded.checks.insert(item.id.clone(), seen.checks);
                    loaded.judged.insert(item.id.clone(), seen.judged);
                }
            }
            for item in &mut loaded.board.items {
                if let Some(judged) = loaded.judged.get(&item.id) {
                    item.judged = *judged;
                }
            }
            Ok(loaded)
        })
    }

    /// Moves every item its facts and the limits let move (FR-005). It writes nothing, and takes
    /// no lock, when nothing changes.
    pub fn advance(&self, reads: Reads<'_>) -> Result<Advanced, StoreError> {
        let still = self.db.run(async {
            let mut tx = self.db.begin_read().await?;
            let mut read = Reading::cached(&self.db, &mut tx).await?;
            let mut loaded = self.load(&mut read, reads).await?;
            tx.commit().await?;
            let (before, decided) = (loaded.tasks.clone(), loaded.decisions.clone());
            let reports = loaded.step_reports.clone();
            let unmarked = !loaded.settle_approvals().is_empty();
            loaded.step(reads);
            let still = !unmarked
                && loaded.write_back(&before, reads.now).is_empty()
                && loaded.pods.is_empty();
            let same = loaded.decisions == decided && loaded.step_reports == reports;
            Ok((still && same).then_some(loaded))
        })?;
        match still {
            Some(after) => Ok(Advanced {
                after,
                ..Advanced::default()
            }),
            None => Ok(self.change(reads, |_| ())?.1),
        }
    }

    /// One board transaction: `f` changes the items it read under the lock, then every item its
    /// facts and the limits let move moves, and all of it is stored together.
    pub fn change<R>(
        &self,
        reads: Reads<'_>,
        f: impl FnOnce(&mut Loaded) -> R,
    ) -> Result<(R, Advanced), StoreError> {
        let (out, done, _) = self
            .change_beside(reads, &Beside::default(), f)?
            .ok_or_else(|| self.db.corrupt("a pod changed under a board change"))?;
        Ok((out, done))
    }

    /// [`Self::change`] that stores `beside` in the same transaction, before `f` reads the board;
    /// it is stored also when no item changes. `None`, and nothing stored, when a row of `beside`
    /// is in another state than it expects.
    #[allow(clippy::type_complexity)]
    pub fn change_beside<R>(
        &self,
        reads: Reads<'_>,
        beside: &Beside,
        f: impl FnOnce(&mut Loaded) -> R,
    ) -> Result<Option<(R, Advanced, Wrote)>, StoreError> {
        let mask = self.db.token_mask();
        self.db.run(async {
            let mut tx = self.db.begin_write().await?;
            self.lock_board(&mut tx).await?;
            let tenant = self.tenant();
            let wrote = beside.write(&mut tx, &tenant, reads.now, &mask).await?;
            let Some(mut wrote) = wrote else {
                return Ok(None);
            };
            let mut loaded = self
                .load(&mut Reading::fresh(&self.db, &mut tx), reads)
                .await?;
            if let Some(unit) = &beside.at_rest {
                if !super::worker_place::rests_in(&mut tx, &tenant, &loaded, unit).await? {
                    return Ok(None);
                }
            }
            // Before the change: what is void now stays void whatever it loosens (#3247 R5).
            let marks = loaded.settle_approvals();
            self.store_void_marks(&mut tx, &marks).await?;
            let (before, decided) = (loaded.tasks.clone(), loaded.decisions.clone());
            let settings = loaded.settings.clone();
            let reports = loaded.step_reports.clone();
            let out = f(&mut loaded);
            let changes = loaded.step(reads);
            let ids = loaded.write_back(&before, reads.now);
            let plan = loaded.plan_write.take();
            let same = loaded.decisions == decided
                && loaded.settings == settings
                && loaded.step_reports == reports;
            if ids.is_empty() && plan.is_none() && same && loaded.pods.is_empty() {
                if !beside.is_empty() || !marks.is_empty() {
                    tx.commit().await?;
                }
                let still = Advanced {
                    after: loaded,
                    messages: wrote.messages.clone(),
                    ..Advanced::default()
                };
                return Ok(Some((out, still, wrote)));
            }
            let mut done = Advanced {
                changed: true,
                ..Advanced::default()
            };
            let mut freed = false;
            for (t, old) in loaded.tasks.iter().zip(&before) {
                if !ids.contains(&t.task.id) {
                    continue;
                }
                self.store_task(&mut tx, t, old, reads.now).await?;
                if t.settings != old.settings {
                    self.store_task_settings(&mut tx, &t.task.id, &t.settings)
                        .await?;
                }
                // What a new start forgets stays linked to the task (#3247 R4).
                let forgot = old.follow.reported.difference(&t.follow.reported);
                super::settings_store::link_in(&mut tx, &tenant, &t.task.id, forgot).await?;
                if let Some(unit) = t.unit.as_deref().filter(|_| goes_on(t, old)) {
                    self.revive(&mut tx, unit, reads.now).await?;
                }
                if let (Some(unit), Some(due)) = (old.unit.as_deref(), go_on_note(t, old)) {
                    self.note_go_on(&mut tx, unit, due).await?;
                }
                for cause in t.blocks().difference(&old.blocks()) {
                    let mark = (t.task.id.clone(), *cause);
                    loaded.block_since.insert(mark, reads.now);
                }
                // Nobody is asked to act on a held task: a mark it got meanwhile is told once the
                // task is resumed (#2956 FR-005).
                let held_at = old.hold.as_ref().map(|h| h.at);
                for cause in t.blocks().iter().filter(|_| !t.on_hold()) {
                    let mark = (t.task.id.clone(), *cause);
                    let since = loaded.block_since.get(&mark).copied().unwrap_or(0);
                    let new = !old.blocks().contains(cause);
                    if new || held_at.is_some_and(|at| since >= at) {
                        done.blocked.push(mark);
                    }
                }
                freed |= t.on_hold() && old.is_open() && !old.on_hold() && !t.place_in(Phase::Todo);
                freed |= t.released() && old.holds_slot();
                let limited = |t: &StoredTask| t.blocks().contains(&BlockCause::BounceLimit);
                if limited(old) && !limited(t) {
                    let closed = self
                        .dismiss_bounce_question(&mut tx, &t.task.id, reads.now)
                        .await?;
                    done.questions_closed.extend(closed);
                    if t.is_open() {
                        done.let_go.push(t.task.id.clone());
                    }
                }
                let given = loaded.answered.as_ref();
                self.settle_go_ahead(&mut tx, (t, old), reads.units, given, reads.now)
                    .await?;
                if t.trouble.told.is_some() && t.trouble.told != old.trouble.told {
                    done.conflicts.push(t.task.id.clone());
                }
                if t.review_reminded_at.is_some() && old.review_reminded_at.is_none() {
                    done.overdue.push(t.task.id.clone());
                }
                if t.merged_without_approval && !old.merged_without_approval {
                    done.unapproved.push(t.task.id.clone());
                }
                if t.no_checks_told.is_some() && old.no_checks_told.is_none() {
                    done.no_checks.push(t.task.id.clone());
                }
            }
            write_reports_in(&mut tx, &tenant, &reports, &loaded.step_reports).await?;
            for unit in std::mem::take(&mut loaded.closed_units) {
                super::units_store::close_in(&mut tx, &tenant, &unit).await?;
            }
            self.store_settings(&mut tx, &settings, &loaded.settings)
                .await?;
            for write in &loaded.pods {
                // Another row than the one it was decided on: all of it is decided again.
                if !super::worker_pods_store::write_in(&mut tx, &tenant, write).await? {
                    return Ok(None);
                }
            }
            self.store_decisions(&mut tx, &decided, &loaded.decisions)
                .await?;
            let was_over = |id: &str| {
                decided
                    .iter()
                    .any(|d| d.decision.id == id && !d.decision.open)
            };
            done.decided = loaded
                .decisions
                .iter()
                .filter(|d| !d.decision.open && !was_over(&d.decision.id))
                .map(|d| d.decision.id.clone())
                .collect();
            for task in loaded.plan_dropped.drain(..) {
                // The comment stays on the issue: the next plan finds it by its marker.
                sqlx::query("DELETE FROM task_plans WHERE tenant_id = $1 AND task_id = $2")
                    .bind(self.tenant())
                    .bind(task)
                    .execute(&mut *tx)
                    .await?;
            }
            if let Some((task, body)) = plan {
                sqlx::query(
                    "INSERT INTO task_plans (tenant_id, task_id, body, plan_version, recorded_at, \
                     posted_version) VALUES ($1, $2, $3, 1, $4, 0) \
                     ON CONFLICT (tenant_id, task_id) DO UPDATE SET body = excluded.body, \
                     plan_version = task_plans.plan_version + 1, \
                     recorded_at = excluded.recorded_at, next_try_at = NULL, post_error = NULL",
                )
                .bind(self.tenant())
                .bind(task)
                .bind(body)
                .bind(reads.now)
                .execute(&mut *tx)
                .await?;
            }
            if let Some((task, flow)) = loaded.flow_write.take() {
                super::task_flows_store::write_in(&mut tx, &tenant, &task, flow, reads.now).await?;
            }
            let begun =
                super::hand_offs_store::begin_in(&mut tx, &tenant, &changes, reads.now).await?;
            loaded.handing_off.extend(begun);
            done.moves = self.store_moves(&mut tx, changes, reads.now).await?;
            // A place in a phase opened, or a dependency got far enough (FR-016). A start that
            // failed gives back a place another coordinator may have been refused meanwhile; one
            // version for each, as [`Capacity::of`] takes them off.
            let failed_starts = done
                .moves
                .iter()
                .filter(|(_, c)| {
                    matches!(c, Change::Moved { cause, .. } if *cause == MoveCause::StartFailed)
                })
                .count();
            let opened = done.moves.iter().any(|(_, c)| match c {
                Change::Moved {
                    cause: MoveCause::StartFailed,
                    ..
                } => false,
                // Its start succeeded, so its place is news for its own coordinator too.
                Change::Moved {
                    cause: MoveCause::NotReady,
                    ..
                } => true,
                Change::Moved { from, to, .. } => *from > Phase::Plan || *to > Phase::Plan,
                Change::Ended { from, .. } => *from != Phase::Todo,
                Change::Slot { .. } => false,
            });
            let raise = i64::from(opened || freed) + i64::try_from(failed_starts).unwrap_or(0);
            if raise > 0 {
                sqlx::query(
                    "INSERT INTO capacity_versions (tenant_id, version) VALUES ($1, $2) \
                     ON CONFLICT (tenant_id) DO UPDATE \
                     SET version = capacity_versions.version + excluded.version",
                )
                .bind(self.tenant())
                .bind(raise)
                .execute(&mut *tx)
                .await?;
            }
            loaded.tell_still_held(&before);
            loaded.tell_go_ahead_ended(&before);
            let orders = Beside {
                messages: std::mem::take(&mut loaded.told),
                audits: std::mem::take(&mut loaded.audited),
                ..Beside::default()
            };
            if let Some(more) = orders.write(&mut tx, &tenant, reads.now, &mask).await? {
                wrote.messages.extend(more.messages);
                wrote.audits.extend(more.audits);
            }
            tx.commit().await?;
            done.after = loaded;
            done.messages.clone_from(&wrote.messages);
            Ok(Some((out, done, wrote)))
        })
    }

    /// Stores the marks of [`Loaded::settle_approvals`] over the current values, for a change of
    /// one that is made outside a board transaction. The caller holds the board's lock.
    pub(crate) async fn settle_in(&self, conn: &mut AnyConnection) -> Result<(), sqlx::Error> {
        let reads = Reads {
            units: &[],
            selections: &BTreeMap::new(),
            registry: None,
            removed: None,
            lost: None,
            back: None,
            daemons: None,
            fresh: false,
            now: 0,
        };
        let marks = self
            .load(&mut Reading::fresh(&self.db, &mut *conn), reads)
            .await?
            .settle_approvals();
        self.store_void_marks(conn, &marks).await
    }

    async fn store_void_marks(
        &self,
        conn: &mut AnyConnection,
        marks: &[(String, Waiver)],
    ) -> Result<(), sqlx::Error> {
        for (task, waiver) in marks {
            let value = some_json(Some(waiver))?;
            let of = Of::Task(task);
            set_in(
                &mut *conn,
                &self.tenant(),
                of,
                APPROVAL_WAIVED,
                value.as_deref(),
            )
            .await?;
        }
        Ok(())
    }

    /// Writes both rows of a task whose overrides changed: an unreadable one goes with them.
    async fn store_task_settings(
        &self,
        conn: &mut AnyConnection,
        task: &str,
        settings: &TaskSettings,
    ) -> Result<(), sqlx::Error> {
        let required = settings.approval_required.map(|at| at.to_string());
        let waived = some_json(settings.approval_waived.as_ref())?;
        for (setting, value) in [(APPROVAL_REQUIRED, required), (APPROVAL_WAIVED, waived)] {
            let (tenant, of) = (self.tenant(), Of::Task(task));
            set_in(&mut *conn, &tenant, of, setting, value.as_deref()).await?;
        }
        Ok(())
    }

    /// Takes the lock of the tenant's board (research R2).
    pub(crate) async fn lock_board(&self, conn: &mut AnyConnection) -> Result<(), sqlx::Error> {
        lock_board_in(conn, &self.tenant()).await
    }

    /// Whether `task` needs a live session, read under the board's lock.
    pub(crate) async fn wants_session_in(
        &self,
        conn: &mut AnyConnection,
        units: &[StoredUnit],
        task: &str,
    ) -> Result<bool, sqlx::Error> {
        let reads = Reads {
            units,
            selections: &BTreeMap::new(),
            registry: None,
            removed: None,
            lost: None,
            back: None,
            daemons: None,
            fresh: false,
            now: 0,
        };
        let loaded = self
            .load(&mut Reading::fresh(&self.db, conn), reads)
            .await?;
        Ok(loaded.wants_session_as_read(task))
    }

    async fn store_moves(
        &self,
        conn: &mut AnyConnection,
        changes: Vec<Change>,
        now: i64,
    ) -> Result<Vec<(i64, Change)>, sqlx::Error> {
        let mut seq: i64 =
            sqlx::query("SELECT COALESCE(MAX(seq), 0) AS s FROM board_moves WHERE tenant_id = $1")
                .bind(self.tenant())
                .fetch_one(&mut *conn)
                .await?
                .try_get("s")?;
        let mut stored = Vec::new();
        // #3141: dates the part of a request; `now` has only seconds.
        let at_ms = super::board::wall_ms();
        for change in changes {
            let (item, from, to, cause) = match &change {
                Change::Moved {
                    item,
                    from,
                    to,
                    cause,
                } => (item, from, to.as_str(), cause),
                Change::Ended {
                    item,
                    from,
                    ending,
                    cause,
                } => (item, from, ending.as_str(), cause),
                Change::Slot { .. } => continue,
            };
            seq += 1;
            sqlx::query(
                "INSERT INTO board_moves (tenant_id, seq, task_id, from_phase, to_phase, cause, at, \
                 at_ms) VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
            )
            .bind(self.tenant())
            .bind(seq)
            .bind(item.clone())
            .bind(from.as_str())
            .bind(to)
            .bind(cause.as_str())
            .bind(now)
            .bind(at_ms)
            .execute(&mut *conn)
            .await?;
            stored.push((seq, change));
        }
        Ok(stored)
    }

    /// The values of each coordinator.
    async fn settings_in(
        &self,
        read: &mut Reading<'_>,
    ) -> Result<BTreeMap<String, CoordinatorSettings>, sqlx::Error> {
        let mut rows =
            super::settings_store::coordinator_rows_in(&mut *read, &self.tenant()).await?;
        let sql = "SELECT id, auto_fix FROM coordinators WHERE tenant_id = $1";
        let coordinators: Vec<(String, i64)> = read
            .rows(sql, &[&self.tenant()])
            .await?
            .iter()
            .map(|row| Ok((row.try_get(0)?, row.try_get(1)?)))
            .collect::<Result<_, sqlx::Error>>()?;
        let mut settings = BTreeMap::new();
        for (id, auto_fix) in coordinators {
            let own = rows.remove(&id).unwrap_or_default();
            let own = own.iter().map(|(s, v)| (s.as_str(), v.as_str()));
            let (read, unreadable) = CoordinatorSettings::read(own, auto_fix != 0);
            for setting in unreadable {
                tracing::warn!(coordinator = %id, setting, "a stored setting was not read");
            }
            settings.insert(id, read);
        }
        Ok(settings)
    }

    /// What the approval of a task comes from, below the task.
    async fn approval_in(
        &self,
        read: &mut Reading<'_>,
        settings: &BTreeMap<String, CoordinatorSettings>,
        limits: &BTreeMap<String, micold_core::coordination::board::Limits>,
    ) -> Result<ApprovalValues, sqlx::Error> {
        let mut values = ApprovalValues::default();
        for (id, own) in settings {
            let of = CoordinatorValues {
                approval: own.approval,
                projects: BTreeSet::new(),
            };
            values.coordinators.insert(id.clone(), of);
        }
        let sql = "SELECT coordinator_id, project FROM coordinator_projects WHERE tenant_id = $1";
        let selected: Vec<(String, String)> = read
            .rows(sql, &[&self.tenant()])
            .await?
            .iter()
            .map(|row| Ok((row.try_get(0)?, row.try_get(1)?)))
            .collect::<Result<_, sqlx::Error>>()?;
        for (id, project) in selected {
            if let Some(of) = values.coordinators.get_mut(&id) {
                of.projects.insert(project);
            }
        }
        let sql = "SELECT identity, require_approval FROM project_registry WHERE tenant_id = $1";
        let projects: Vec<(String, i64)> = read
            .rows(sql, &[&self.tenant()])
            .await?
            .iter()
            .map(|row| Ok((row.try_get(0)?, row.try_get(1)?)))
            .collect::<Result<_, sqlx::Error>>()?;
        for (identity, required) in projects {
            let of = ProjectValues {
                required: required != 0,
                no_checks_green: limits.get(&identity).is_some_and(|l| l.no_checks_green),
            };
            values.projects.insert(identity, of);
        }
        Ok(values)
    }

    /// Writes the values of `after` that are not those of `before`.
    async fn store_settings(
        &self,
        conn: &mut AnyConnection,
        before: &BTreeMap<String, CoordinatorSettings>,
        after: &BTreeMap<String, CoordinatorSettings>,
    ) -> Result<(), sqlx::Error> {
        for (id, own) in after {
            let was = before.get(id);
            if was.map(|was| was.auto_fix) != Some(own.auto_fix) {
                sqlx::query(
                    "UPDATE coordinators SET auto_fix = $3 WHERE tenant_id = $1 AND id = $2",
                )
                .bind(self.tenant())
                .bind(id.clone())
                .bind(i64::from(own.auto_fix != Some(false)))
                .execute(&mut *conn)
                .await?;
            }
            if was.map(|was| was.approval) != Some(own.approval) {
                let value = own.approval.map(Approval::as_str);
                let of = Of::Coordinator(id);
                set_in(&mut *conn, &self.tenant(), of, "approval", value).await?;
            }
        }
        Ok(())
    }

    async fn store_task(
        &self,
        conn: &mut AnyConnection,
        t: &StoredTask,
        old: &StoredTask,
        now: i64,
    ) -> Result<(), sqlx::Error> {
        let (phase, holds, want) = match &t.place {
            ItemState::Open(o) => (o.phase.as_str(), o.holds_slot(), o.want),
            ItemState::Ended(e) => (e.as_str(), true, None),
        };
        sqlx::query(
            "UPDATE queue_tasks SET phase = $3, phase_since = $4, want = $5, want_cause = $6, \
             want_since = $7, holds_slot = $8, fast_path = $9, reported_at = $10, \
             no_checks_since = $11, no_checks_told = $12, state = $13, cause = $14, \
             version = $15, updated_at = $16, started_at = $17, bounces = $18, failure_log = $19, \
             return_evidence = $20, plan_invalid = $21, attempt = $22, reject_note = $23, \
             review_reminded_at = $24, review_since = $25, review_waited = $26, \
             merged_without_approval = $27, \
             unit_id = CASE WHEN $28 = 1 THEN NULL ELSE unit_id END, after_task = $29, \
             start_refusal = CASE WHEN $30 = 1 THEN start_refusal ELSE NULL END, \
             last_start = CASE WHEN $31 = 1 THEN NULL ELSE last_start END, \
             start_cause = CASE WHEN $31 = 1 THEN NULL ELSE start_cause END, \
             told_at = CASE WHEN $31 = 1 THEN NULL ELSE told_at END, \
             on_hold_at = $32, on_hold_by = $33, on_hold_for = $34, resumed_at = $35, \
             hold_note = $36, first_order = $37, first_by = $38, first_at = $39, orders = $40, \
             auto_start_held = COALESCE($41, auto_start_held), \
             trouble = $42, auto_fix = $43, follow = $45, \
             flow_refusal = CASE WHEN $30 = 1 THEN COALESCE($44, flow_refusal) ELSE NULL END, \
             handoff = $46, dead_since = $47, slot_released = $48 \
             WHERE tenant_id = $1 AND id = $2",
        )
        .bind(self.tenant())
        .bind(t.task.id.clone())
        .bind(phase)
        .bind(t.since)
        .bind(want.map(|w| w.to.as_str().to_owned()))
        .bind(want.map(|w| w.cause.as_str().to_owned()))
        .bind(want.map(|w| w.since))
        .bind(i64::from(holds))
        .bind(i64::from(t.fast_path))
        .bind(t.reported_at)
        .bind(t.no_checks_since)
        .bind(t.no_checks_told)
        .bind(t.task.state.as_str())
        .bind(t.task.cause.map(|c| c.as_str().to_owned()))
        .bind(i64::try_from(t.task.version).unwrap_or(i64::MAX))
        .bind(t.updated_at)
        .bind(t.started_at)
        .bind(i64::from(t.bounces))
        .bind(json_text(&t.failure_log, t.failure_log.is_empty())?)
        .bind(json_text(&t.evidence, t.evidence.0.is_empty())?)
        .bind(t.plan_invalid.clone())
        .bind(i64::from(t.attempt))
        .bind(t.reject_note.clone())
        .bind(t.review_reminded_at)
        .bind(t.review.since)
        .bind(t.review.waited)
        .bind(i64::from(t.merged_without_approval))
        .bind(i64::from(old.unit.is_some() && t.unit.is_none()))
        .bind(t.task.after.clone())
        .bind(i64::from(t.place_in(Phase::Todo)))
        // A claim: what the task was told and how its last start ended are over.
        .bind(i64::from(
            old.place_in(Phase::Todo) && !t.place_in(Phase::Todo)
                || old.last_start.is_some() && t.last_start.is_none(),
        ))
        .bind(t.hold.as_ref().map(|h| h.at))
        .bind(some_json(t.hold.as_ref().map(|h| &h.by))?)
        .bind(t.hold.as_ref().and_then(|h| h.for_task.clone()))
        .bind(t.waits_since())
        .bind(some_json(t.hold_note.as_ref())?)
        .bind(
            t.first
                .as_ref()
                .map(|f| i64::try_from(f.order).unwrap_or(i64::MAX)),
        )
        .bind(some_json(t.first.as_ref().map(|f| &f.by))?)
        .bind(t.first.as_ref().map(|f| f.at))
        .bind(t.orders)
        // Marked first again: the start that failed is over (#2956 FR-015). Not ready: nothing starts it.
        .bind((old.held != t.held).then_some(i64::from(t.held)))
        .bind(json_text(
            &t.trouble,
            t.trouble == TroubleRecord::default(),
        )?)
        .bind((t.auto_fix != AutoFix::Default).then(|| t.auto_fix.as_str()))
        .bind(some_json(
            t.flow_refusal
                .as_ref()
                .filter(|_| t.flow_refusal != old.flow_refusal),
        )?)
        .bind(json_text(&t.follow, t.follow == Follow::default())?)
        .bind(some_json(t.handoff.as_ref())?)
        .bind(t.dead_since)
        .bind(i64::from(t.released()))
        .execute(&mut *conn)
        .await?;
        for gone in old.blocks().difference(&t.blocks()) {
            sqlx::query(
                "DELETE FROM task_blocks WHERE tenant_id = $1 AND task_id = $2 AND cause = $3",
            )
            .bind(self.tenant())
            .bind(t.task.id.clone())
            .bind(gone.as_str())
            .execute(&mut *conn)
            .await?;
        }
        for new in t.blocks().difference(&old.blocks()) {
            sqlx::query(
                "INSERT INTO task_blocks (tenant_id, task_id, cause, detail, since) \
                 VALUES ($1, $2, $3, NULL, $4)",
            )
            .bind(self.tenant())
            .bind(t.task.id.clone())
            .bind(new.as_str())
            .bind(now)
            .execute(&mut *conn)
            .await?;
        }
        Ok(())
    }

    /// The capacity version as each coordinator counts it (FR-016).
    pub fn capacity(&self) -> Result<Capacity, StoreError> {
        self.db.run(async {
            // One snapshot: a failed start raises the version and adds its move together.
            let rows = sqlx::query(
                "SELECT v.version, f.coordinator_id, f.failures FROM capacity_versions v \
                 LEFT JOIN (SELECT t.tenant_id, t.coordinator_id, COUNT(*) AS failures \
                 FROM board_moves b JOIN queue_tasks t \
                 ON t.tenant_id = b.tenant_id AND t.id = b.task_id \
                 WHERE b.cause = $2 GROUP BY t.tenant_id, t.coordinator_id) f \
                 ON f.tenant_id = v.tenant_id WHERE v.tenant_id = $1",
            )
            .bind(self.tenant())
            .bind(MoveCause::StartFailed.as_str())
            .fetch_all(self.db.pool())
            .await?;
            let mut capacity = Capacity::default();
            for row in &rows {
                capacity.version = row.try_get("version")?;
                let coordinator: Option<String> = row.try_get("coordinator_id")?;
                if let Some(coordinator) = coordinator {
                    let failures = row.try_get("failures")?;
                    capacity.own_failures.insert(coordinator, failures);
                }
            }
            Ok(capacity)
        })
    }

    /// The text of the plan of `task` and when it was recorded.
    pub fn plan(&self, task: &str) -> Result<Option<(String, i64)>, StoreError> {
        self.db.run(async {
            sqlx::query_as(
                "SELECT body, recorded_at FROM task_plans WHERE tenant_id = $1 AND task_id = $2",
            )
            .bind(self.tenant())
            .bind(task.to_owned())
            .fetch_optional(self.db.pool())
            .await
        })
    }

    /// The plans to post now: not on the issue in their latest version, not held by a run that
    /// started in the last minute, and not waiting for a retry.
    pub fn due_plans(&self, now: i64) -> Result<Vec<DuePlan>, StoreError> {
        // The times are judged here: a query that binds the clock could not be kept.
        let sql =
            "SELECT p.task_id, p.body, p.plan_version, p.recorded_at, p.comment_id, t.title, \
             t.project, t.issue_repository, t.issue_number, p.next_try_at, p.posting_at \
             FROM task_plans p \
             JOIN queue_tasks t ON t.tenant_id = p.tenant_id AND t.id = p.task_id \
             WHERE p.tenant_id = $1 AND p.posted_version < p.plan_version \
             AND t.issue_number IS NOT NULL AND t.issue_repository IS NOT NULL \
             ORDER BY p.recorded_at";
        let rows = self.db.run(self.db.select_cached(sql, &[&self.tenant()]))?;
        let by = |r: &AnyRow, column: &str, at: i64| {
            let stored: Result<Option<i64>, _> = r.try_get(column);
            stored.map_or(true, |stored| stored.is_none_or(|t| t <= at))
        };
        rows.iter()
            .filter(|r| by(r, "next_try_at", now) && by(r, "posting_at", now - CLAIM_SECS))
            .map(|r| {
                Ok(DuePlan {
                    task: r.try_get("task_id")?,
                    title: r.try_get("title")?,
                    project: r.try_get("project")?,
                    repository: r.try_get("issue_repository")?,
                    issue: u64::try_from(r.try_get::<i64, _>("issue_number")?).unwrap_or(0),
                    body: r.try_get("body")?,
                    version: r.try_get("plan_version")?,
                    recorded_at: r.try_get("recorded_at")?,
                    comment: r.try_get("comment_id")?,
                })
            })
            .collect::<Result<_, sqlx::Error>>()
            .map_err(|e| self.db.corrupt(format!("a plan: {e}")))
    }

    /// Claims `due` for one minute. Whether this run holds it; false too when its text changed.
    pub fn claim_plan(&self, due: &DuePlan, now: i64) -> Result<bool, StoreError> {
        let changed = self.db.run(async {
            sqlx::query(
                "UPDATE task_plans SET posting_at = $3 WHERE tenant_id = $1 AND task_id = $2 \
                 AND (posting_at IS NULL OR posting_at <= $4) AND plan_version = $5 \
                 AND posted_version < plan_version",
            )
            .bind(self.tenant())
            .bind(due.task.clone())
            .bind(now)
            .bind(now - CLAIM_SECS)
            .bind(due.version)
            .execute(self.db.pool())
            .await
        })?;
        Ok(changed.rows_affected() == 1)
    }

    /// `due` is on the issue as `comment`; a plan recorded meanwhile stays due. Nothing changes when
    /// the claim of `claimed_at` was taken over.
    pub fn plan_posted(
        &self,
        due: &DuePlan,
        comment: &str,
        claimed_at: i64,
    ) -> Result<(), StoreError> {
        self.db
            .run(async {
                sqlx::query(
                    "UPDATE task_plans SET comment_id = $3, posted_version = $4, posting_at = NULL, \
                     post_error = NULL, next_try_at = NULL WHERE tenant_id = $1 AND task_id = $2 \
                     AND posting_at = $5",
                )
                .bind(self.tenant())
                .bind(due.task.clone())
                .bind(comment.to_owned())
                .bind(due.version)
                .bind(claimed_at)
                .execute(self.db.pool())
                .await
            })
            .map(|_| ())
    }

    /// `due` was not posted for `reason`; it is tried again at `next`. Nothing changes when the claim
    /// of `claimed_at` was taken over.
    pub fn plan_failed(
        &self,
        due: &DuePlan,
        reason: &str,
        next: i64,
        claimed_at: i64,
    ) -> Result<(), StoreError> {
        self.db
            .run(async {
                sqlx::query(
                    "UPDATE task_plans SET posting_at = NULL, post_error = $3, next_try_at = $4 \
                     WHERE tenant_id = $1 AND task_id = $2 AND posting_at = $5",
                )
                .bind(self.tenant())
                .bind(due.task.clone())
                .bind(reason.to_owned())
                .bind(next)
                .bind(claimed_at)
                .execute(self.db.pool())
                .await
            })
            .map(|_| ())
    }

    /// The number of the last move of every item that is in `phase`, with its cause: what a boot
    /// needs to tell again what a crash left untold.
    pub fn entered(&self, phase: Phase) -> Result<Vec<(i64, String, MoveCause)>, StoreError> {
        let rows = self.db.run(async {
            sqlx::query(
                "SELECT b.seq, b.task_id, b.cause FROM board_moves b JOIN queue_tasks t \
                 ON t.tenant_id = b.tenant_id AND t.id = b.task_id AND t.phase = b.to_phase \
                 WHERE b.tenant_id = $1 AND b.to_phase = $2 ORDER BY b.seq",
            )
            .bind(self.tenant())
            .bind(phase.as_str())
            .fetch_all(self.db.pool())
            .await
        })?;
        rows.iter()
            .map(|r| {
                let cause: String = r.try_get("cause")?;
                Ok((
                    r.try_get("seq")?,
                    r.try_get("task_id")?,
                    known(MoveCause::parse(&cause), "move cause")?,
                ))
            })
            .collect::<Result<_, sqlx::Error>>()
            .map_err(|e| self.db.corrupt(format!("a board move: {e}")))
    }

    /// The unread `phase_open` events whose worker still has to act on them: its task is in IMPLEMENT
    /// since that move and not on hold, no message after a resume tells of it, and its unit runs in
    /// the session the event is addressed to. Of parked units, or of the others.
    pub(crate) fn unread_go_ons(&self, parked: bool) -> Result<Vec<GoOn>, StoreError> {
        let sql = "SELECT m.id, b.task_id, b.seq, t.coordinator_id, u.session_id, t.hold_note, \
                 COALESCE(s.pointer_pending, 0) AS line_made FROM queue_tasks t \
                 JOIN board_moves b ON b.tenant_id = t.tenant_id AND b.task_id = t.id \
                 AND b.seq = (SELECT MAX(l.seq) FROM board_moves l \
                 WHERE l.tenant_id = t.tenant_id AND l.task_id = t.id) \
                 JOIN units u ON u.tenant_id = t.tenant_id AND u.id = t.unit_id \
                 JOIN messages m ON m.tenant_id = t.tenant_id \
                 AND m.coordinator_id = t.coordinator_id AND m.from_session = $3 \
                 AND m.request_id = $4 || ':' || t.id || ':' || CAST(b.seq AS TEXT) \
                 AND m.kind = 'event' AND m.to_session = u.session_id \
                 LEFT JOIN message_state s ON s.tenant_id = m.tenant_id AND s.message_id = m.id \
                 WHERE t.tenant_id = $1 AND t.phase = $2 AND t.on_hold_at IS NULL \
                 AND b.to_phase = $2 AND b.cause = $5 AND u.state = 'running' \
                 AND (u.parked_at IS NOT NULL) = ($6 = '1') AND s.acked_at IS NULL ORDER BY m.seq";
        let tenant = self.tenant();
        let parked = if parked { "1" } else { "0" };
        let binds = [
            tenant.as_str(),
            Phase::Implement.as_str(),
            RUNTIME_SENDER,
            PHASE_OPEN_EVENT,
            MoveCause::Planned.as_str(),
            parked,
        ];
        let rows = self.db.run(self.db.select_cached(sql, &binds))?;
        let read = |r: &AnyRow| -> Result<Option<GoOn>, sqlx::Error> {
            let seq = r.try_get("seq")?;
            let note: Option<HoldNote> = json_of(r, "hold_note")?;
            if note.is_some_and(|n| n.covers_move(seq)) {
                return Ok(None);
            }
            Ok(Some(GoOn {
                message: r.try_get("id")?,
                task: r.try_get("task_id")?,
                seq,
                coordinator: r.try_get("coordinator_id")?,
                session: r.try_get("session_id")?,
                line_made: r.try_get::<i64, _>("line_made")? != 0,
            }))
        };
        rows.iter()
            .filter_map(|r| read(r).transpose())
            .collect::<Result<_, _>>()
            .map_err(|e| self.db.corrupt(format!("a go-on event: {e}")))
    }
}
