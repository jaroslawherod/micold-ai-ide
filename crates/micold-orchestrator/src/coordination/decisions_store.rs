//! What was decided about the items in REVIEW/SHIP (#2814 M3, migration 0028). The board
//! transaction reads the decisions, changes them with the items they are about, and stores the ones
//! that changed, so that a move and the end of its approval are never apart (FR-042).

use crate::platform::store::{Keyed, Reading};
use std::collections::BTreeSet;

use micold_core::coordination::board::{
    gate, latest, DecidedPr, Decision, DecisionKind, Ending, Gate, ItemState, MoveCause, Open,
    Phase, PrFacts, PrResult, Ready,
};
use micold_core::coordination::pr_monitor::PrState;
use micold_core::coordination::settings::Approval;
use sqlx::any::AnyRow;
use sqlx::{AnyConnection, Row};

use crate::coordination::board_store::Loaded;
use crate::coordination::queue_store::SqlQueueStore;

/// A decision with what the rules do not read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredDecision {
    /// The item.
    pub task: String,
    /// What the rules read; `open` and `merging` follow the times below.
    pub decision: Decision,
    /// Who decided: the id and the name. None for the runtime's own.
    pub by: Option<(String, String)>,
    /// What the user wrote.
    pub note: Option<String>,
    /// Unix seconds.
    pub decided_at: i64,
    /// When it became void, and why.
    pub void: Option<(i64, MoveCause)>,
    /// The merge request under way: since when, Unix seconds, and its pull request.
    pub merging: Option<(i64, String)>,
    /// When it was carried out, Unix seconds.
    pub finished_at: Option<i64>,
    /// Why it could not be carried out yet.
    pub error: Option<String>,
    /// For the runtime's own: where the "not required" of its last claim came from (#3247).
    pub approval_source: Option<String>,
}

impl StoredDecision {
    /// Takes `open` and `merging` of the rules from the stored times.
    pub(crate) fn derive(&mut self) {
        self.decision.open = self.void.is_none() && self.finished_at.is_none();
        self.decision.merging = self.merging.is_some();
    }

    /// Whether the runtime merged a pull request under it.
    pub fn merged_any(&self) -> bool {
        let merged = |h: &DecidedPr| h.result == Some(PrResult::Merged);
        self.decision.heads.iter().any(merged)
    }

    fn decode(row: &AnyRow) -> Result<Self, sqlx::Error> {
        let bad = |what: &str| sqlx::Error::Decode(format!("a decision with {what}").into());
        let kind: String = row.try_get("kind")?;
        let heads: String = row.try_get("heads")?;
        let user: Option<String> = row.try_get("by_user")?;
        let name: Option<String> = row.try_get("by_name")?;
        let void_at: Option<i64> = row.try_get("void_at")?;
        let void_cause: Option<String> = row.try_get("void_cause")?;
        let since: Option<i64> = row.try_get("merging_at")?;
        let pr: Option<String> = row.try_get("merging_pr")?;
        let void = void_at
            .map(|at| {
                let cause = void_cause.as_deref().and_then(MoveCause::parse);
                cause
                    .map(|c| (at, c))
                    .ok_or_else(|| bad("an unknown cause"))
            })
            .transpose()?;
        let mut stored = Self {
            task: row.try_get("task_id")?,
            decision: Decision {
                id: row.try_get("id")?,
                kind: DecisionKind::parse(&kind).ok_or_else(|| bad("an unknown kind"))?,
                open: false,
                merging: false,
                heads: serde_json::from_str(&heads).map_err(|_| bad("unreadable heads"))?,
            },
            by: user.map(|u| (u, name.unwrap_or_default())),
            note: row.try_get("note")?,
            decided_at: row.try_get("decided_at")?,
            void,
            merging: since.zip(pr),
            finished_at: row.try_get("finished_at")?,
            error: row.try_get("error")?,
            approval_source: row.try_get("approval_source")?,
        };
        stored.derive();
        Ok(stored)
    }
}

/// What a user or the runtime decides about an item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewDecision {
    /// Its id.
    pub id: String,
    /// What.
    pub kind: DecisionKind,
    /// The user's id and name; none for the runtime's own.
    pub by: Option<(String, String)>,
    /// What the user wrote.
    pub note: Option<String>,
    /// Repository, number and head commit of each pull request the user saw.
    pub heads: Vec<(String, u64, String)>,
}

/// Why a decision is refused; nothing changed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DecideRefusal {
    /// No such item.
    NotFound,
    /// It is not in REVIEW/SHIP.
    NotInReview,
    /// It is on hold: only a rejection is taken (#2956 FR-009).
    OnHold,
    /// It waits for the user's go-ahead: no approval is taken (#3072 FR-013).
    WaitsForGoAhead,
    /// Its pull requests are at other commits than the user saw.
    HeadsChanged,
    /// Another decision came first.
    AlreadyDecided {
        /// What was decided.
        kind: DecisionKind,
        /// By whom; none for the runtime.
        by: Option<String>,
    },
}

impl Loaded {
    /// The decisions of the item `id`, oldest first.
    pub fn decisions(&self, id: &str) -> impl Iterator<Item = &StoredDecision> {
        let id = id.to_owned();
        self.decisions.iter().filter(move |d| d.task == id)
    }

    /// The decision about the item `id` that holds.
    pub fn decision(&self, id: &str) -> Option<&StoredDecision> {
        self.decisions(id).find(|d| d.decision.open)
    }

    /// Decides about the item `id` (FR-041): the first decision wins, and only for the commits the
    /// user saw. A user's decision takes the place of the runtime's own while no merge of it is
    /// under way.
    pub fn decide(&mut self, id: &str, new: NewDecision, now: i64) -> Result<(), DecideRefusal> {
        let item = self.board.item(id).ok_or(DecideRefusal::NotFound)?;
        // Changes may be asked for while the checks still run (#3178).
        let in_ci = item.phase() == Some(Phase::Ci) && new.kind == DecisionKind::Changes;
        if item.phase() != Some(Phase::ReviewShip) && !in_ci {
            return Err(DecideRefusal::NotInReview);
        }
        let rejects = matches!(
            new.kind,
            DecisionKind::RejectClose | DecisionKind::RejectTodo
        );
        if item.open().is_some_and(Open::on_hold) && !rejects {
            return Err(DecideRefusal::OnHold);
        }
        let waits = self.task(id).is_some_and(|t| t.trouble.stopped().is_some());
        if waits && new.kind.merges() {
            return Err(DecideRefusal::WaitsForGoAhead);
        }
        let held = self
            .decisions
            .iter()
            .position(|d| d.task == id && d.decision.open);
        if let Some(d) = held.map(|at| &self.decisions[at]) {
            let gives_way = d.decision.kind == DecisionKind::Auto
                && d.merging.is_none()
                && new.kind != DecisionKind::Auto;
            if !gives_way {
                return Err(DecideRefusal::AlreadyDecided {
                    kind: d.decision.kind,
                    by: d.by.as_ref().map(|(_, name)| name.clone()),
                });
            }
        }
        let facts = self.facts.get(id).cloned().unwrap_or_default();
        let mut open = latest(&facts.prs);
        open.retain(|pr| pr.state == PrState::Open);
        let now_at: BTreeSet<_> = open
            .iter()
            .map(|pr| (pr.repository.clone(), pr.number, pr.head.clone()))
            .collect();
        // Without an open one there is nothing to merge, and still something to send back or reject.
        let nothing = now_at.is_empty() && new.kind.merges();
        if nothing || now_at != new.heads.iter().cloned().collect() {
            return Err(DecideRefusal::HeadsChanged);
        }
        // The first approval of a pull request makes it ready for review, once (FR-056); one that
        // ended before it could leaves that to the next.
        let made = |d: &StoredDecision, pr: &PrFacts| {
            d.decision.kind == DecisionKind::Approve
                && d.decision
                    .entry(pr)
                    .is_some_and(|e| matches!(e.ready, Some(Ready::Done | Ready::Already)))
        };
        let first = |pr: &PrFacts| {
            new.kind == DecisionKind::Approve && !self.decisions(id).any(|d| made(d, pr))
        };
        let heads = open
            .iter()
            .map(|pr| DecidedPr {
                repository: pr.repository.clone(),
                number: pr.number,
                head: pr.head.clone(),
                result: None,
                result_at: None,
                reason: None,
                refused_facts: None,
                ready: first(pr).then_some(if pr.draft { Ready::Due } else { Ready::Already }),
                tries: None,
            })
            .collect();
        if let Some(at) = held {
            self.decisions[at].finished_at = Some(now);
            self.decisions[at].derive();
        }
        let mut stored = StoredDecision {
            task: id.to_owned(),
            decision: Decision {
                id: new.id,
                kind: new.kind,
                open: true,
                merging: false,
                heads,
            },
            by: new.by,
            note: new.note,
            decided_at: now,
            void: None,
            merging: None,
            finished_at: None,
            error: None,
            approval_source: None,
        };
        stored.derive();
        self.decisions.push(stored);
        self.decided(id);
        Ok(())
    }

    /// Changes the open decision about the item `id`; whether there is one.
    pub fn edit_decision(&mut self, id: &str, edit: impl FnOnce(&mut StoredDecision)) -> bool {
        let open = |d: &&mut StoredDecision| d.task == id && d.decision.open;
        let Some(d) = self.decisions.iter_mut().find(open) else {
            return false;
        };
        edit(d);
        d.derive();
        self.decided(id);
        true
    }

    /// What the merge of the item `id` waits for.
    pub fn gate(&self, id: &str) -> Gate {
        match (self.board.item(id), self.facts.get(id)) {
            (Some(item), Some(facts)) => gate(&self.board, item, facts),
            _ => Gate::Closed,
        }
    }

    /// The latest pull requests of the item `id`, one of each repository.
    pub fn pulls(&self, id: &str) -> Vec<PrFacts> {
        self.facts
            .get(id)
            .map(|f| latest(&f.prs).into_iter().cloned().collect())
            .unwrap_or_default()
    }

    /// The pull request `key` of the item `id`, also when a newer one took its place.
    pub fn pull(&self, id: &str, key: &str) -> Option<PrFacts> {
        let prs = &self.facts.get(id)?.prs;
        prs.iter().find(|pr| pr.key() == key).cloned()
    }

    /// Whether a request about the pull request `key` of the item `id` may go out at `now`: after
    /// one that failed it waits.
    pub fn is_due(&self, id: &str, key: &str, now: i64) -> bool {
        let entry = |d: &StoredDecision| {
            let mut heads = d.decision.heads.iter();
            heads.find(|h| h.key() == key).is_none_or(|h| h.is_due(now))
        };
        self.decision(id).is_none_or(entry)
    }

    /// Whether the item `id` merges without an approval (FR-049), by its value in force (#3247).
    pub fn merges_alone(&self, id: &str) -> bool {
        self.task(id)
            .is_some_and(|t| self.approval_of(t).value == Approval::NotRequired)
    }

    /// Every decision, void and finished ones too.
    pub fn all_decisions(&self) -> &[StoredDecision] {
        &self.decisions
    }

    /// Notes what became of the request to close pull request `at` of the decision `id`, which may
    /// be over: its result, or none when it failed and is sent again.
    pub fn note_close(
        &mut self,
        id: &str,
        at: usize,
        result: Option<PrResult>,
        reason: Option<String>,
        now: i64,
    ) {
        let Some(d) = self.decisions.iter_mut().find(|d| d.decision.id == id) else {
            return;
        };
        if let Some(entry) = d.decision.heads.get_mut(at) {
            entry.reason = reason;
            if result.is_some() {
                (entry.result, entry.result_at, entry.tries) = (result, Some(now), None);
            } else {
                entry.failed(now);
            }
        }
    }

    /// Ends the runtime's own decisions of items that need an approval now (FR-049); one whose
    /// merge is under way ends with it.
    pub(crate) fn end_auto(&mut self, now: i64) {
        let over: Vec<String> = self
            .decisions
            .iter()
            .filter(|d| d.decision.open && d.decision.kind == DecisionKind::Auto)
            .filter(|d| d.merging.is_none() && self.facts.contains_key(&d.task))
            .filter(|d| !self.merges_alone(&d.task))
            .map(|d| d.task.clone())
            .collect();
        for id in over {
            self.edit_decision(&id, |d| d.finished_at = Some(now));
        }
    }

    /// The rules read the decisions as they are now.
    pub(crate) fn decided(&mut self, id: &str) {
        let all = self.decisions(id).map(|d| d.decision.clone()).collect();
        self.facts.entry(id.to_owned()).or_default().decisions = all;
    }

    /// The approval of the item `id` does not hold any more; its results stay (FR-042).
    pub(crate) fn void(&mut self, id: &str, cause: MoveCause, now: i64) {
        self.edit_decision(id, |d| {
            if d.decision.kind.merges() && d.merging.is_none() {
                d.void = Some((now, cause));
            }
        });
    }

    /// Ends the decisions about items that left REVIEW/SHIP because of `cause`: an approval is void
    /// unless its item is DONE, any other is carried out with the move.
    pub(crate) fn left_review(&mut self, id: &str, cause: MoveCause, now: i64) {
        let item = self.board.item(id);
        if item.is_none_or(|i| i.phase() == Some(Phase::ReviewShip)) {
            return;
        }
        // Merged: in HANDOFF or done, so an approval was carried out.
        let done = item.is_some_and(|i| {
            i.state == ItemState::Ended(Ending::Done) || cause == MoveCause::Merged
        });
        self.edit_decision(id, |d| {
            if d.decision.kind.merges() && !done {
                d.void = Some((now, cause));
            } else {
                d.finished_at = Some(now);
            }
        });
    }
}

impl SqlQueueStore {
    /// Every decision, in the order they were made.
    pub(crate) async fn decisions_in(
        &self,
        read: &mut Reading<'_>,
    ) -> Result<Vec<StoredDecision>, sqlx::Error> {
        let query = Keyed {
            select: "SELECT id, task_id, kind, by_user, by_name, note, heads, decided_at, void_at, \
             void_cause, merging_at, merging_pr, finished_at, error, approval_source FROM task_decisions \
             WHERE tenant_id = $1",
            key: "task_id",
            column: "task_id",
            group: "",
            order: &["decided_at", "id"],
        };
        read.keyed(&query, &[&self.tenant()])
            .await?
            .iter()
            .map(|row| StoredDecision::decode(row))
            .collect()
    }

    /// Stores `decisions` where they differ from `before`. An ended one goes first: only one of an
    /// item is open at a time.
    pub(crate) async fn store_decisions(
        &self,
        conn: &mut AnyConnection,
        before: &[StoredDecision],
        decisions: &[StoredDecision],
    ) -> Result<(), sqlx::Error> {
        let mut changed: Vec<&StoredDecision> =
            decisions.iter().filter(|d| !before.contains(d)).collect();
        changed.sort_by_key(|d| d.decision.open);
        for d in changed {
            let heads = serde_json::to_string(&d.decision.heads)
                .map_err(|e| sqlx::Error::Encode(e.to_string().into()))?;
            sqlx::query(
                "INSERT INTO task_decisions (tenant_id, id, task_id, kind, by_user, by_name, note, \
                 heads, decided_at, void_at, void_cause, merging_at, merging_pr, finished_at, error, \
                 approval_source) \
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16) \
                 ON CONFLICT (tenant_id, id) DO UPDATE SET heads = excluded.heads, \
                 void_at = excluded.void_at, void_cause = excluded.void_cause, \
                 merging_at = excluded.merging_at, merging_pr = excluded.merging_pr, \
                 finished_at = excluded.finished_at, error = excluded.error, \
                 approval_source = excluded.approval_source",
            )
            .bind(self.tenant())
            .bind(d.decision.id.clone())
            .bind(d.task.clone())
            .bind(d.decision.kind.as_str())
            .bind(d.by.as_ref().map(|(id, _)| id.clone()))
            .bind(d.by.as_ref().map(|(_, name)| name.clone()))
            .bind(d.note.clone())
            .bind(heads)
            .bind(d.decided_at)
            .bind(d.void.map(|(at, _)| at))
            .bind(d.void.map(|(_, cause)| cause.as_str().to_owned()))
            .bind(d.merging.as_ref().map(|(at, _)| *at))
            .bind(d.merging.as_ref().map(|(_, pr)| pr.clone()))
            .bind(d.finished_at)
            .bind(d.error.clone())
            .bind(d.approval_source.clone())
            .execute(&mut *conn)
            .await?;
        }
        Ok(())
    }
}
