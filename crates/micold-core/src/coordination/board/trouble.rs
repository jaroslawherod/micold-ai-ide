//! Failed checks and conflicts of an item's pull requests (#3072): what is wrong now, what its worker
//! was given of it, and what it still has to be told.

use super::*;

/// What is wrong with one pull request at one commit. One without a failed check and without a
/// conflict does not exist.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PrTrouble {
    /// The commit.
    pub head: String,
    /// The failed checks GitHub named.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub checks: Vec<CheckLink>,
    /// The start of its newest failed check; none when no check failed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub checks_key: Option<String>,
    /// It conflicts with its base.
    pub conflict: bool,
    /// Its base branch, when a read named it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub base: Option<String>,
}

/// What is wrong with the pull requests of an item, by [`PrFacts::key`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Trouble(pub BTreeMap<String, PrTrouble>);

impl Trouble {
    /// Whether nothing is wrong.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// The evidence of a worker that has it: none of it returns the item again.
    pub fn evidence(&self) -> Evidence {
        let entry = |t: &PrTrouble| PrEvidence {
            checks: (t.checks_key.iter())
                .map(|key| (t.head.clone(), key.clone()))
                .collect(),
            conflicts: t.conflict.then(|| t.head.clone()).into_iter().collect(),
            ..PrEvidence::default()
        };
        Evidence(
            self.0
                .iter()
                .map(|(pr, t)| (pr.clone(), entry(t)))
                .collect(),
        )
    }

    /// Whether nothing of it is news to somebody who knows `other`: the same commits, no other failed
    /// check, no other conflict. A check that failed again is the same one; GitHub's newest failed
    /// run stands for checks without a name.
    fn within(&self, other: &Self) -> bool {
        self.0.iter().all(|(pr, t)| {
            other.0.get(pr).is_some_and(|o| {
                let named = |c: &CheckLink| o.checks.iter().any(|held| held.name == c.name);
                let checks = if t.checks.is_empty() {
                    t.checks_key <= o.checks_key
                } else {
                    t.checks.iter().all(named)
                };
                t.head == o.head && checks && (!t.conflict || o.conflict)
            })
        })
    }

    /// The part of it whose commits are in `heads`.
    fn at(&self, heads: &BTreeMap<String, String>) -> Self {
        let mut part = self.clone();
        part.0.retain(|pr, t| heads.get(pr) == Some(&t.head));
        part
    }

    /// Adds what `held` remembers of the same commits, as far as the last read does not say that it is
    /// gone: a failed check stays while any check of its pull request runs, also beside one that failed
    /// again, or cannot be read, a conflict while GitHub computes it, and both until the first read
    /// since the report.
    fn remember(&mut self, held: &Self, facts: &Facts) {
        for pr in latest(&facts.prs) {
            let known = held.0.get(&pr.key()).filter(|known| known.head == pr.head);
            let Some(known) = known.filter(|_| pr.state == PrState::Open) else {
                continue;
            };
            let unread = !is_fresh(facts, pr);
            let failed = known.checks_key.is_some()
                && (unread || pr.checks_unfinished || matches!(pr.ci, Ci::Pending | Ci::Unknown));
            let conflict = known.conflict && (unread || pr.conflict_unknown);
            if !failed && !conflict {
                continue;
            }
            let now = self.0.entry(pr.key()).or_insert_with(|| PrTrouble {
                head: pr.head.clone(),
                base: pr.base.clone().or_else(|| known.base.clone()),
                ..PrTrouble::default()
            });
            if failed {
                // What failed again is named as it is now, in the place it had.
                let again = std::mem::replace(&mut now.checks, known.checks.clone());
                for check in again {
                    match now.checks.iter_mut().find(|held| held.name == check.name) {
                        Some(held) => *held = check,
                        None => now.checks.push(check),
                    }
                }
                now.checks_key = now.checks_key.take().max(known.checks_key.clone());
            }
            now.conflict |= conflict;
        }
    }

    /// Adds the conflicts of `new`. What is known of another commit of the same pull request is over.
    fn add_conflicts(&mut self, new: &Self) {
        for (pr, t) in &new.0 {
            match self.0.get_mut(pr).filter(|held| held.head == t.head) {
                Some(held) => (held.conflict, held.base) = (true, t.base.clone()),
                None => {
                    self.0.insert(pr.clone(), t.clone());
                }
            }
        }
    }
}

/// What a return gives the worker, or the last one gave.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Given {
    /// The trouble there was.
    pub trouble: Trouble,
    /// It went into the evidence: the worker is to fix it.
    pub cleared: bool,
    /// Who let the worker fix it; none when nobody was asked.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub by: Option<String>,
}

/// The last conflict the worker was told of while it was at work.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ToldConflict {
    /// Its number in the item, for the key of the message.
    pub n: u32,
    /// The conflicts.
    pub trouble: Trouble,
}

/// What a user says to the question about the trouble of an item (#3072).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GoAhead {
    /// The worker fixes it.
    GoOn,
    /// The item stays where it is.
    LeaveIt,
}

impl GoAhead {
    /// Both, in the order the user reads them.
    pub const ALL: [Self; 2] = [Self::GoOn, Self::LeaveIt];

    /// The option as the user reads it.
    pub fn label(self) -> &'static str {
        match self {
            Self::GoOn => "Go on",
            Self::LeaveIt => "Leave it",
        }
    }

    /// The text in the audit log.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::GoOn => "go_on",
            Self::LeaveIt => "leave_it",
        }
    }
}

/// How far the user is with the trouble of a held item.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum HoldState {
    /// The item is on hold, so nobody was asked yet.
    Unasked,
    /// The question numbered `n` is open.
    Asked {
        /// Its number in the item.
        n: u32,
    },
    /// The user left it.
    Left {
        /// Who.
        by: String,
        /// When, Unix seconds.
        at: i64,
    },
    /// The user let the worker fix it: the item returns once there is room.
    GoOn {
        /// Who.
        by: String,
        /// When, Unix seconds.
        at: i64,
        /// The commits of its open pull requests at the answer, by [`PrFacts::key`].
        heads: BTreeMap<String, String>,
    },
}

/// Trouble that the user decides about before the item returns (FR-013).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TroubleHold {
    /// Since when, Unix seconds.
    pub since: i64,
    /// The trouble.
    pub trouble: Trouble,
    /// How far the user is with it.
    #[serde(flatten)]
    pub state: HoldState,
}

impl TroubleHold {
    /// Whether the item stays where it is: always, but after **Go on**.
    pub fn stops(&self) -> bool {
        !matches!(self.state, HoldState::GoOn { .. })
    }
}

/// How the wait of an item for the user's go-ahead ended (#3072 FR-021).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HoldEnd {
    /// The user picked **Go on**.
    GoOn,
    /// Nothing is wrong any more.
    Cleared,
    /// A new commit replaced the one that was wrong.
    NewCommit,
    /// The auto-fix value in force became ON.
    SettingOn,
    /// Changes are requested, which return the item in any case.
    ChangesRequested,
    /// The item ended or was rejected.
    Ended,
}

impl HoldEnd {
    /// The text in the message to the coordinator.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::GoOn => "go_on",
            Self::Cleared => "cleared",
            Self::NewCommit => "new_commit",
            Self::SettingOn => "setting_on",
            Self::ChangesRequested => "changes_requested",
            Self::Ended => "ended",
        }
    }

    /// How `hold` ended without an answer in a look at `facts`, whose trouble of now is `trouble`.
    pub(super) fn of(hold: &TroubleHold, facts: &Facts, trouble: &Trouble) -> Self {
        if !trouble.is_empty() {
            return if facts.ask_first {
                Self::ChangesRequested
            } else {
                Self::SettingOn
            };
        }
        let replaced = |pr: &PrFacts| {
            let held = hold.trouble.0.get(&pr.key());
            pr.state == PrState::Open && held.is_some_and(|held| held.head != pr.head)
        };
        if latest(&facts.prs).into_iter().any(replaced) {
            return Self::NewCommit;
        }
        Self::Cleared
    }
}

/// What the runtime remembers of the trouble of an item. A message told again after a crash is built
/// from it, not from a newer read.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct TroubleRecord {
    /// Counts what was told; never reset, so that no key comes twice.
    pub seq: u32,
    /// The trouble the user decides about.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hold: Option<TroubleHold>,
    /// What the last return gave the worker.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub returned: Option<Given>,
    /// The last conflict told in IMPLEMENT.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub told: Option<ToldConflict>,
}

impl TroubleRecord {
    /// The number of the question that is open; none without one.
    pub fn asked(&self) -> Option<u32> {
        match self.hold.as_ref()?.state {
            HoldState::Asked { n } => Some(n),
            _ => None,
        }
    }

    /// The hold while the item waits for the user's go-ahead.
    pub fn stopped(&self) -> Option<&TroubleHold> {
        self.hold.as_ref().filter(|hold| hold.stops())
    }

    /// `by` answers the question numbered `n` at `now`, with the pull requests as `prs` says. Whether
    /// that question was open.
    pub fn answer(&mut self, n: u32, answer: GoAhead, by: &str, now: i64, prs: &[PrFacts]) -> bool {
        if self.asked() != Some(n) {
            return false;
        }
        let Some(hold) = &mut self.hold else {
            return false;
        };
        let (by, at) = (by.to_owned(), now);
        hold.state = match answer {
            GoAhead::LeaveIt => HoldState::Left { by, at },
            GoAhead::GoOn => {
                let open = latest(prs).into_iter();
                let open = open.filter(|pr| pr.state == PrState::Open);
                let heads = open.map(|pr| (pr.key(), pr.head.clone())).collect();
                HoldState::GoOn { by, at, heads }
            }
        };
        true
    }

    /// The item moved to `to` because of `cause`, with `given` for its worker. A return keeps it; an
    /// accepted report and a rejection to TODO end what was given. Every move ends the hold.
    pub fn moved(&mut self, to: Phase, cause: MoveCause, given: Given) {
        self.hold = None;
        let returns = cause.is_return() && matches!(to, Phase::Plan | Phase::Implement);
        if !returns && !matches!(cause, MoveCause::Reported | MoveCause::RejectedToTodo) {
            return;
        }
        self.told = None;
        self.returned = (returns && !given.trouble.is_empty()).then_some(given);
    }

    /// Judges `trouble` of an item in CI or REVIEW/SHIP and moves the hold on (data-model.md,
    /// *Transitions*). `changes`: changes are requested, which return the item in any case. What a
    /// return of now gives the worker; one that is not `cleared` returns nothing by itself.
    pub(super) fn judge(
        &mut self,
        facts: &Facts,
        mut trouble: Trouble,
        on_hold: bool,
        changes: bool,
    ) -> Given {
        let held = self.hold.take();
        if let Some(held) = &held {
            trouble.remember(&held.trouble, facts);
        }
        if trouble.is_empty() || !facts.ask_first {
            return Given {
                trouble,
                cleared: true,
                by: None,
            };
        }
        let mut before = held;
        if let Some(hold) = &mut before {
            if let HoldState::GoOn { by, heads, .. } = &hold.state {
                let part = trouble.at(heads);
                if !part.is_empty() {
                    let given = Given {
                        trouble: part,
                        cleared: true,
                        by: Some(by.clone()),
                    };
                    hold.trouble = trouble;
                    self.hold = before;
                    return given;
                }
                // Its commits are gone: the answer is over.
                before = None;
            }
        }
        if !changes {
            self.hold = Some(self.hold_on(before, facts.now, trouble.clone(), on_hold));
        }
        Given {
            trouble,
            cleared: false,
            by: None,
        }
    }

    /// The hold for `trouble` after `before`. A question whose trouble changed is replaced.
    fn hold_on(
        &mut self,
        before: Option<TroubleHold>,
        now: i64,
        trouble: Trouble,
        on_hold: bool,
    ) -> TroubleHold {
        let since = before.as_ref().map_or(now, |hold| hold.since);
        let kept = before.map(|hold| {
            let known = trouble.within(&hold.trouble);
            let keeps = match hold.state {
                HoldState::Asked { .. } => known && hold.trouble.within(&trouble),
                HoldState::Left { .. } => known,
                HoldState::Unasked | HoldState::GoOn { .. } => false,
            };
            // A question that is open follows its trouble also while the item is on hold.
            let asks = matches!(hold.state, HoldState::Asked { .. });
            (keeps.then_some(hold.state), asks)
        });
        let (kept, asks) = kept.unwrap_or_default();
        let state = kept.unwrap_or_else(|| {
            if on_hold && !asks {
                return HoldState::Unasked;
            }
            self.seq += 1;
            HoldState::Asked { n: self.seq }
        });
        TroubleHold {
            since,
            trouble,
            state,
        }
    }

    /// The worker hears of `conflicts` at work: in a message that is due anyway (`named`), else in one
    /// of its own.
    pub(super) fn tell(&mut self, conflicts: Trouble, named: bool) {
        if named {
            let given = self.returned.get_or_insert_with(|| Given {
                trouble: Trouble::default(),
                cleared: true,
                by: None,
            });
            if !given.cleared {
                // The rest of it was not handed over: the next report is judged on it.
                given.trouble = Trouble::default();
                given.cleared = true;
            }
            given.trouble.add_conflicts(&conflicts);
            return;
        }
        self.seq += 1;
        self.told = Some(ToldConflict {
            n: self.seq,
            trouble: conflicts,
        });
    }
}

/// The failed checks and conflicts that an item in CI or REVIEW/SHIP was not returned for yet.
pub(super) fn trouble_now(phase: Phase, facts: &Facts) -> Trouble {
    let approval = facts.approval().filter(|_| phase == Phase::ReviewShip);
    let one = |pr: &PrFacts| {
        // The branch went back to a commit that was handed over before, after a report of another.
        let reset = facts.evidence.reset_since_report(pr);
        let failed = pr.ci == Ci::Failing && (!facts.evidence.has_checks(pr) || reset);
        // A known one still ends each approval once (FR-044).
        let known = approval.map_or_else(
            || facts.evidence.has_conflict(pr) && !reset,
            |d| facts.evidence.has_refused(pr, &d.id),
        );
        let conflict = pr.conflict && !known;
        (failed || conflict).then(|| PrTrouble {
            head: pr.head.clone(),
            checks: if failed { pr.checks.clone() } else { vec![] },
            checks_key: failed.then(|| pr.checks_key.clone()),
            conflict,
            base: pr.base.clone(),
        })
    };
    let prs = fresh(facts).into_iter();
    Trouble(prs.filter_map(|pr| Some((pr.key(), one(pr)?))).collect())
}

/// The conflicts of an item in IMPLEMENT that its worker does not know of.
pub(super) fn untold_conflicts(facts: &Facts) -> Trouble {
    // The user decides first: the next report is judged (#3072 FR-013).
    if facts.ask_first {
        return Trouble::default();
    }
    let prs = fresh(facts).into_iter();
    let new = prs.filter(|pr| pr.conflict && !facts.evidence.has_conflict(pr));
    let entry = |pr: &PrFacts| PrTrouble {
        head: pr.head.clone(),
        conflict: true,
        base: pr.base.clone(),
        ..PrTrouble::default()
    };
    Trouble(new.map(|pr| (pr.key(), entry(pr))).collect())
}

/// The conflicts of the evidence that a read says are gone (FR-011), for [`Evidence::forget`]. Unknown
/// is not gone. A commit that is behind its base stays known as that.
pub(super) fn cleared(facts: &Facts) -> Evidence {
    let clear = |pr: &&PrFacts| {
        pr.state == PrState::Open
            && !pr.conflict
            && !pr.conflict_unknown
            && facts.evidence.has_conflict(pr)
    };
    let entry = |pr: &PrFacts| PrEvidence {
        conflicts: [pr.head.clone()].into(),
        behind: pr.behind.then(|| pr.head.clone()).into_iter().collect(),
        ..PrEvidence::default()
    };
    let prs = facts.prs.iter().filter(clear);
    Evidence(prs.map(|pr| (pr.key(), entry(pr))).collect())
}

#[cfg(test)]
mod tests {
    use super::super::returns::seeds;
    use super::super::tests::{item, pr, reported, tight, With};
    use super::*;
    use crate::coordination::settings::resolve;

    const WEB: &str = "web#1";

    fn see(item: &Item, facts: &Facts) -> Observation {
        let board = tight(vec![item.clone()], 8);
        observe(&board, &board.items[0], facts).unwrap()
    }

    fn conflicting() -> PrFacts {
        PrFacts {
            conflict: true,
            base: Some("main".into()),
            ..pr("web", 1, PrState::Open, Ci::Passing)
        }
    }

    /// Facts of an item at work that reported nothing since it came back.
    fn at_work(prs: Vec<PrFacts>) -> Facts {
        Facts {
            reported_at: None,
            ..reported(prs)
        }
    }

    /// Stores what `seen` says without a move, as the board does.
    fn keep(facts: &mut Facts, seen: &Observation) {
        facts.evidence.forget(&seen.forget);
        facts.evidence.add(seen.tell_conflict.clone());
        facts.trouble = seen.record.clone();
    }

    /// Stores what `seen` says with the move it wants.
    fn go(facts: &mut Facts, seen: Observation) {
        keep(facts, &seen);
        let (to, cause) = seen.want.unwrap();
        facts.evidence.add(seen.evidence);
        facts.trouble.moved(to, cause, seen.given);
        if to == Phase::Implement {
            facts.reported_at = None;
        }
    }

    const RETURNS: Option<(Phase, MoveCause)> = Some((Phase::Implement, MoveCause::Conflict));

    #[test]
    fn an_override_goes_before_the_value_of_the_coordinator() {
        for (own, coordinator, in_force) in [
            (AutoFix::Default, true, true),
            (AutoFix::Default, false, false),
            (AutoFix::On, false, true),
            (AutoFix::Off, true, false),
        ] {
            let coordinator = (!coordinator).then_some(false);
            let found = resolve(own.own(), coordinator, None, true);
            assert_eq!(found.value, in_force, "{own:?}");
            let text = serde_json::to_value(own).unwrap();
            assert_eq!(text, own.as_str());
            assert_eq!(AutoFix::parse(text.as_str()), own);
        }
        assert_eq!(AutoFix::parse(None), AutoFix::Default);
    }

    #[test]
    fn a_conflict_that_cleared_and_comes_back_on_the_same_commit_is_new() {
        let (ci, work) = (item("t", Phase::Ci), item("t", Phase::Implement));
        let mut facts = reported(vec![conflicting()]);
        let first = see(&ci, &facts);
        assert_eq!(first.want, RETURNS);
        go(&mut facts, first);
        // Not known is not gone.
        (facts.prs[0].conflict, facts.prs[0].conflict_unknown) = (false, true);
        assert_eq!(see(&work, &facts).forget, Evidence::default());
        facts.prs[0].conflict_unknown = false;
        let gone = see(&work, &facts);
        keep(&mut facts, &gone);
        assert!(!facts.evidence.returned());
        facts.prs[0].conflict = true;
        facts.reported_at = Some(10);
        assert_eq!(see(&work, &facts).judged, Judged::Accepted);
        assert_eq!(see(&ci, &facts).want, RETURNS);
    }

    #[test]
    fn a_commit_known_as_behind_stays_behind_and_its_conflict_is_new() {
        let review = item("t", Phase::ReviewShip);
        let mut facts = Facts {
            approval_off: true,
            ..reported(vec![PrFacts {
                behind: true,
                ..pr("web", 1, PrState::Open, Ci::Passing)
            }])
        };
        // As stored before the upgrade: behind was kept among the conflicts.
        let old = r#"{"web#1":{"conflicts":["h1"]}}"#;
        facts.evidence = serde_json::from_str(old).unwrap();
        let seen = see(&review, &facts);
        assert_eq!(seen.want, None);
        keep(&mut facts, &seen);
        assert_eq!(facts.evidence.0[WEB].behind, ["h1".to_owned()].into());
        assert!(facts.evidence.0[WEB].conflicts.is_empty());
        assert_eq!(see(&review, &facts).want, None, "still known");
        (facts.prs[0].conflict, facts.prs[0].behind) = (true, false);
        assert_eq!(see(&review, &facts).want, RETURNS);
        // A return for behind is kept as that from the start.
        facts.evidence = Evidence::default();
        (facts.prs[0].conflict, facts.prs[0].behind) = (false, true);
        let behind = see(&review, &facts);
        assert_eq!(behind.want, Some((Phase::Implement, MoveCause::Behind)));
        assert_eq!(behind.evidence.0[WEB].behind, ["h1".to_owned()].into());
        assert!(behind.evidence.0[WEB].conflicts.is_empty());
        assert!(behind.evidence.returned());
        // Only a merge is refused: outside of it, approval switched off returns nothing.
        facts.evidence = Evidence::default();
        let ci = see(&item("t", Phase::Ci), &facts);
        assert!(ci.evidence.0[WEB].behind.is_empty(), "{:?}", ci.evidence);
    }

    #[test]
    fn a_conflict_at_work_is_told_once_and_moves_nothing() {
        let work = item("t", Phase::Implement);
        let mut facts = at_work(vec![conflicting()]);
        let seen = see(&work, &facts);
        assert_eq!((seen.want, seen.judged), (None, Judged::Accepted));
        let told = seen.record.told.clone().unwrap();
        assert_eq!((told.n, seen.record.seq), (1, 1));
        assert_eq!(told.trouble.0[WEB].base.as_deref(), Some("main"));
        assert_eq!(seen.tell_conflict, told.trouble.evidence());
        keep(&mut facts, &seen);
        let again = see(&work, &facts);
        assert_eq!(again.tell_conflict, Evidence::default());
        assert_eq!(again.record, facts.trouble);
        // The next commit that conflicts is news.
        facts.prs[0].head = "h2".into();
        assert_eq!(see(&work, &facts).record.told.unwrap().n, 2);
    }

    #[test]
    fn a_conflict_at_work_waits_while_nobody_is_to_be_told() {
        let conflict = || at_work(vec![conflicting()]);
        let quiet = |item: &Item, facts: &Facts| {
            let seen = see(item, facts);
            assert_eq!(seen.tell_conflict, Evidence::default());
            assert_eq!(seen.record, facts.trouble);
        };
        let work = item("t", Phase::Implement);
        let mut held = work.clone();
        assert!(held.hold());
        quiet(&held, &conflict());
        let mut limited = work.clone().blocked(BlockCause::BounceLimit);
        limited.bounces = 3;
        quiet(&limited, &conflict());
        // Reported: accepted, and waiting for the read that judges it.
        quiet(&work, &reported(vec![conflicting()]));
        let mut unread = reported(vec![PrFacts {
            facts_at: 5,
            ..conflicting()
        }]);
        unread.evidence.0.entry(WEB.into()).or_default().reviews = ["r1".to_owned()].into();
        assert_eq!(see(&work, &unread).judged, Judged::Unread);
        quiet(&work, &unread);
        // Back in PLAN it waits too, and is told on entering IMPLEMENT.
        quiet(&item("t", Phase::Plan), &conflict());
        assert!(see(&work, &conflict()).record.told.is_some());
        // Its plan does not hold: it leaves IMPLEMENT.
        let wrong = Facts {
            plan_invalid: true,
            ..conflict()
        };
        quiet(&work, &wrong);
        // A failed check at work is not told.
        let failed = pr("web", 1, PrState::Open, Ci::Failing);
        quiet(&work, &at_work(vec![failed]));
    }

    #[test]
    fn a_message_that_is_due_anyway_names_the_conflict() {
        let work = item("t", Phase::Implement);
        let named = |item: &Item, facts: &Facts| {
            let seen = see(item, facts);
            assert_eq!((seen.record.seq, &seen.record.told), (0, &None));
            assert!(seen.tell_conflict.returned());
            seen.record.returned.unwrap().trouble.0[WEB].clone()
        };
        let resumed = Facts {
            resuming: true,
            ..at_work(vec![conflicting()])
        };
        assert!(named(&work, &resumed).conflict);
        // The answer about too many failed checks: the count is reset, the mark goes with this look.
        let mut facts = reported(vec![PrFacts {
            conflict: false,
            ci: Ci::Failing,
            ..conflicting()
        }]);
        let failed = see(&item("t", Phase::Ci), &facts);
        go(&mut facts, failed);
        facts.prs[0].conflict = true;
        let both = named(&work.blocked(BlockCause::BounceLimit), &facts);
        assert_eq!(
            (both.checks_key.as_deref(), both.conflict),
            (Some("t1"), true)
        );
    }

    #[test]
    fn a_report_with_the_same_conflict_is_not_accepted() {
        let work = item("t", Phase::Implement);
        let mut facts = reported(vec![conflicting()]);
        let first = see(&item("t", Phase::Ci), &facts);
        go(&mut facts, first);
        facts.reported_at = Some(10);
        let again = see(&work, &facts);
        assert_eq!((again.want, again.judged), (None, Judged::StillConflicts));
        // GitHub computes it anew: the answer stays.
        (facts.prs[0].conflict, facts.prs[0].conflict_unknown) = (false, true);
        assert_eq!(see(&work, &facts).judged, Judged::StillConflicts);
        // Failed checks go first.
        facts.prs[0].ci = Ci::Failing;
        let key = ("h1".to_owned(), "t1".to_owned());
        facts.evidence.0.get_mut(WEB).unwrap().checks = [key].into();
        assert_eq!(see(&work, &facts).judged, Judged::StillFailed);
        // A new commit is accepted and returns, though it conflicts too (US1 scenario 6).
        facts.prs[0] = PrFacts {
            head: "h2".into(),
            ..conflicting()
        };
        let pushed = see(&work, &facts);
        assert_eq!(pushed.want, Some((Phase::Ci, MoveCause::Reported)));
        go(&mut facts, pushed);
        assert_eq!(facts.trouble.returned, None, "what was given is over");
        assert_eq!(see(&item("t", Phase::Ci), &facts).want, RETURNS);
    }

    #[test]
    fn a_branch_that_went_back_to_a_commit_that_conflicted_returns_the_item() {
        let ci = item("t", Phase::Ci);
        let mut facts = reported(vec![conflicting()]);
        facts.evidence.0.insert(
            WEB.into(),
            PrEvidence {
                conflicts: ["h1".to_owned()].into(),
                reported: Some("h2".into()),
                ..PrEvidence::default()
            },
        );
        assert_eq!(see(&ci, &facts).want, RETURNS);
    }

    #[test]
    fn a_return_keeps_what_it_gave_whatever_the_next_read_says() {
        let build = CheckLink {
            name: "build".into(),
            url: None,
        };
        let mut facts = reported(vec![PrFacts {
            ci: Ci::Failing,
            checks: vec![build.clone()],
            ..conflicting()
        }]);
        let failed = see(&item("t", Phase::Ci), &facts);
        let cause = Some((Phase::Implement, MoveCause::ChecksFailed));
        assert_eq!(failed.want, cause);
        go(&mut facts, failed);
        let given = facts.trouble.returned.clone().unwrap();
        assert!(given.cleared && given.by.is_none());
        let web = &given.trouble.0[WEB];
        assert_eq!((&web.checks, web.conflict), (&vec![build], true));
        // Its checks run again.
        facts.prs[0].ci = Ci::Pending;
        let seen = see(&item("t", Phase::Implement), &facts);
        assert_eq!(seen.record, facts.trouble);
        let text = serde_json::to_string(&facts.trouble).unwrap();
        assert_eq!(
            serde_json::from_str::<TroubleRecord>(&text).unwrap(),
            facts.trouble
        );
        // A return without trouble has nothing of the old one; a rejection keeps only the count.
        let plan = (Phase::Plan, MoveCause::PlanInvalid);
        facts.trouble.moved(plan.0, plan.1, Given::default());
        assert_eq!(facts.trouble, TroubleRecord::default());
        facts.trouble.tell(given.trouble, false);
        let todo = (Phase::Todo, MoveCause::RejectedToTodo);
        facts.trouble.moved(todo.0, todo.1, Given::default());
        let kept = TroubleRecord {
            seq: 1,
            ..TroubleRecord::default()
        };
        assert_eq!(facts.trouble, kept);
    }

    #[test]
    fn the_same_facts_again_tell_nothing() {
        for (phase, facts) in [
            (Phase::Implement, at_work(vec![conflicting()])),
            (Phase::Ci, reported(vec![conflicting()])),
        ] {
            let mut facts = facts;
            let seen = see(&item("t", phase), &facts);
            match seen.want {
                Some(_) => go(&mut facts, seen),
                None => keep(&mut facts, &seen),
            }
            let back = item("t", Phase::Implement);
            for _ in 0..2 {
                let again = see(&back, &facts);
                assert_eq!(again.want, None);
                assert_eq!(again.record, facts.trouble);
                assert_eq!(again.tell_conflict, Evidence::default());
                keep(&mut facts, &again);
            }
        }
    }

    // The user decides first (#3072 M3).

    const HELD: [BlockCause; 1] = [BlockCause::GoAhead];

    fn failing() -> PrFacts {
        PrFacts {
            checks: vec![CheckLink {
                name: "build".into(),
                url: None,
            }],
            ..pr("web", 1, PrState::Open, Ci::Failing)
        }
    }

    /// Facts of a reported item with OFF.
    fn off(prs: Vec<PrFacts>) -> Facts {
        Facts {
            ask_first: true,
            now: 100,
            ..reported(prs)
        }
    }

    /// Looks at an item in `phase`, sees that it is held, and keeps that.
    fn hold(phase: Phase, facts: &mut Facts) -> Observation {
        let seen = see(&item("t", phase), facts);
        assert_eq!(seen.want, None);
        assert_eq!(seen.blocks, HELD.into());
        keep(facts, &seen);
        seen
    }

    fn answer(facts: &mut Facts, says: GoAhead) {
        let n = facts.trouble.asked().unwrap();
        assert!(!facts.trouble.answer(n + 1, says, "ann", 200, &facts.prs));
        assert!(facts.trouble.answer(n, says, "ann", 200, &facts.prs));
        assert!(!facts.trouble.answer(n, says, "bob", 201, &facts.prs));
    }

    #[test]
    fn off_holds_the_item_in_its_place_and_asks_once() {
        for phase in [Phase::Ci, Phase::ReviewShip] {
            let mut facts = off(vec![PrFacts {
                conflict: true,
                ..failing()
            }]);
            let mut board = tight(vec![item("t", phase)], 8);
            let seen = observe(&board, &board.items[0], &facts).unwrap();
            let held = seen.record.hold.clone().unwrap();
            assert_eq!((held.since, &held.state), (100, &HoldState::Asked { n: 1 }));
            let web = &held.trouble.0[WEB];
            assert_eq!((web.checks.len(), web.conflict), (1, true));
            absorb(&mut board, "t", &seen, 100);
            assert_eq!(settle(&mut board, 100), []);
            let open = board.items[0].open().unwrap();
            assert_eq!(
                (open.phase, open.slot, open.want),
                (phase, Slot::Taken, None)
            );
            assert_eq!(open.blocks, HELD.into());
            keep(&mut facts, &seen);
            facts.now = 300;
            // The same check failed again: the same trouble.
            facts.prs[0].checks_key = "t2".into();
            hold(phase, &mut facts);
            let hold = facts.trouble.hold.as_ref().unwrap();
            assert_eq!((hold.since, facts.trouble.asked()), (100, Some(1)));
            let text = serde_json::to_string(&facts.trouble).unwrap();
            assert_eq!(
                serde_json::from_str::<TroubleRecord>(&text).unwrap(),
                facts.trouble
            );
        }
    }

    #[test]
    fn an_item_on_hold_is_asked_about_once_it_is_resumed() {
        let mut board = tight(vec![item("t", Phase::Ci)], 8);
        assert!(board.items[0].hold());
        let mut facts = off(vec![failing()]);
        for _ in 0..2 {
            let seen = observe(&board, &board.items[0], &facts).unwrap();
            assert_eq!(seen.record.hold.as_ref().unwrap().state, HoldState::Unasked);
            assert_eq!((seen.record.seq, seen.blocks.clone()), (0, HELD.into()));
            keep(&mut facts, &seen);
        }
        assert!(board.items[0].resume(5));
        let seen = observe(&board, &board.items[0], &facts).unwrap();
        assert_eq!(seen.record.asked(), Some(1));
        assert_eq!(seen.record.hold.unwrap().since, 100);
    }

    #[test]
    fn go_on_returns_the_item_uncounted_and_leave_it_keeps_it() {
        let mut facts = off(vec![
            failing(),
            PrFacts {
                conflict: true,
                ..pr("api", 2, PrState::Open, Ci::Passing)
            },
        ]);
        hold(Phase::Ci, &mut facts);
        let hold_now = facts.trouble.hold.clone().unwrap();
        assert_eq!(hold_now.trouble.0.len(), 2, "one question for both");
        let mut left = facts.clone();
        answer(&mut left, GoAhead::LeaveIt);
        for _ in 0..2 {
            hold(Phase::Ci, &mut left);
            let state = left.trouble.hold.clone().unwrap().state;
            let by = "ann".to_owned();
            assert_eq!(state, HoldState::Left { by, at: 200 });
        }

        answer(&mut facts, GoAhead::GoOn);
        let mut board = tight(vec![item("t", Phase::Ci)], 8);
        board.items[0].bounces = 2;
        let seen = observe(&board, &board.items[0], &facts).unwrap();
        assert_eq!(seen.want, Some((Phase::Implement, MoveCause::ChecksFailed)));
        assert_eq!((&seen.blocks, seen.uncounted), (&BTreeSet::new(), true));
        absorb(&mut board, "t", &seen, 200);
        assert_eq!(settle(&mut board, 200).len(), 1);
        let back = &board.items[0];
        assert_eq!((back.bounces, back.uncounted), (2, false));
        assert_eq!(back.open().unwrap().blocks, BTreeSet::new());
        go(&mut facts, seen);
        assert_eq!(facts.trouble.hold, None);
        let given = facts.trouble.returned.clone().unwrap();
        assert_eq!(given.by.as_deref(), Some("ann"));
        assert!(given.cleared && given.trouble.0.len() == 2);
        // Reported unchanged it is refused; with a new commit it is asked about again.
        facts.reported_at = Some(10);
        let work = item("t", Phase::Implement);
        assert_eq!(see(&work, &facts).judged, Judged::StillFailed);
        facts.prs[1].head = "h2".into();
        facts.prs[0].head = "h2".into();
        assert_eq!(see(&work, &facts).judged, Judged::Accepted);
        hold(Phase::Ci, &mut facts);
        assert_eq!(facts.trouble.asked(), Some(2));
    }

    #[test]
    fn a_held_item_is_not_returned_for_an_old_base_and_keeps_its_approval() {
        let behind = PrFacts {
            behind: true,
            ..pr("api", 2, PrState::Open, Ci::Passing)
        };
        let mut facts = off(vec![failing(), behind]);
        facts.approval_off = true;
        let seen = hold(Phase::ReviewShip, &mut facts);
        assert_eq!(seen.void, None);
        answer(&mut facts, GoAhead::GoOn);
        let seen = see(&item("t", Phase::ReviewShip), &facts);
        assert_eq!(seen.evidence.0["api#2"].behind, ["h1".to_owned()].into());
    }

    #[test]
    fn requested_changes_return_the_item_and_do_not_clear_its_trouble() {
        let mut facts = off(vec![failing()]);
        hold(Phase::Ci, &mut facts);
        facts.prs[0].changes_review = Some("r1".into());
        let seen = see(&item("t", Phase::Ci), &facts);
        let changes = Some((Phase::Implement, MoveCause::ChangesRequested));
        assert_eq!((seen.want, seen.blocks.len()), (changes, 0));
        let on = Facts {
            ask_first: false,
            ..facts.clone()
        };
        assert!(see(&item("t", Phase::Ci), &on).given.cleared);
        go(&mut facts, seen);
        let given = facts.trouble.returned.clone().unwrap();
        assert_eq!((given.cleared, given.by), (false, None));
        assert!(facts.evidence.0[WEB].checks.is_empty());
        // The next report asks.
        facts.reported_at = Some(10);
        let work = see(&item("t", Phase::Implement), &facts);
        assert_eq!(work.want, Some((Phase::Ci, MoveCause::Reported)));
        hold(Phase::Ci, &mut facts);
    }

    #[test]
    fn the_review_clock_stands_while_the_item_is_held() {
        let clock = ReviewClock {
            waited: 5,
            since: Some(100),
        };
        let stood = ReviewClock {
            waited: 15,
            since: None,
        };
        let held = item("t", Phase::ReviewShip).blocked(BlockCause::GoAhead);
        assert_eq!(clock.tick(&held, 110), stood);
        let free = stood.tick(&item("t", Phase::ReviewShip), 120);
        assert_eq!(free.since, Some(120));
    }

    #[test]
    fn with_off_trouble_outside_of_ci_and_review_waits_for_the_next_report() {
        for phase in [Phase::Plan, Phase::Implement] {
            let mut facts = at_work(vec![conflicting()]);
            facts.ask_first = true;
            let seen = see(&item("t", phase), &facts);
            assert_eq!(seen.record, TroubleRecord::default());
            assert_eq!((seen.want, seen.blocks.len()), (None, 0));
        }
        // The question about too many failed checks stays.
        let limited = item("t", Phase::Implement).blocked(BlockCause::BounceLimit);
        let limited = Item {
            bounces: 3,
            ..limited
        };
        let mut facts = at_work(vec![failing()]);
        facts.ask_first = true;
        let seen = see(&limited, &facts);
        assert_eq!(seen.blocks, [BlockCause::BounceLimit].into());
        assert_eq!(seen.record.hold, None);
    }

    // Changes while work runs (#3072 M4).

    /// Looks at an item in CI that waited and does not any more; how that ended.
    fn over(facts: &Facts) -> (Observation, HoldEnd) {
        let seen = see(&item("t", Phase::Ci), facts);
        assert_eq!((seen.record.stopped(), seen.blocks.len()), (None, 0));
        let end = seen.hold_ended.unwrap();
        (seen, end)
    }

    #[test]
    fn a_hold_stays_while_a_read_does_not_say_that_its_trouble_is_gone() {
        let mut facts = off(vec![PrFacts {
            conflict: true,
            ..failing()
        }]);
        hold(Phase::Ci, &mut facts);
        let held = facts.trouble.clone();
        for ci in [Ci::Pending, Ci::Unknown] {
            let pr = &mut facts.prs[0];
            (pr.ci, pr.checks) = (ci, vec![]);
            (pr.conflict, pr.conflict_unknown) = (false, true);
            hold(Phase::Ci, &mut facts);
            assert_eq!(facts.trouble, held, "{ci:?}");
        }
        // Reported again and not read since.
        facts.prs[0].ci = Ci::Passing;
        facts.reported_at = Some(30);
        hold(Phase::Ci, &mut facts);
        assert_eq!(facts.trouble, held);
        // Read: the check passed, the conflict is not known yet. That is another question.
        facts.prs[0].facts_at = 40;
        hold(Phase::Ci, &mut facts);
        assert_eq!(facts.trouble.asked(), Some(2));
        let web = facts.trouble.hold.as_ref().unwrap().trouble.0[WEB].clone();
        assert_eq!((web.checks_key, web.conflict), (None, true));
        facts.prs[0].conflict_unknown = false;
        let (seen, end) = over(&facts);
        assert_eq!(end, HoldEnd::Cleared);
        assert_eq!(seen.want, Some((Phase::ReviewShip, MoveCause::Green)));
    }

    /// FR-017: a check that fails while another one still runs says nothing of that one.
    #[test]
    fn checks_that_fail_one_by_one_in_a_rerun_change_nothing() {
        let named = |names: &[&str]| -> Vec<CheckLink> {
            let link = |name: &&str| CheckLink {
                name: (*name).into(),
                url: None,
            };
            names.iter().map(link).collect()
        };
        for says in [None, Some(GoAhead::LeaveIt)] {
            let mut facts = off(vec![PrFacts {
                checks: named(&["a", "b"]),
                ..failing()
            }]);
            hold(Phase::Ci, &mut facts);
            if let Some(says) = says {
                answer(&mut facts, says);
            }
            let held = facts.trouble.hold.clone().unwrap();
            // Both run again, one of them fails first, then the other one too.
            for (ci, checks, key, unfinished) in [
                (Ci::Pending, vec![], "", true),
                (Ci::Failing, named(&["b"]), "t2", true),
                (Ci::Failing, named(&["a"]), "t2", true),
                (Ci::Failing, named(&["a", "b"]), "t3", false),
            ] {
                let pr = &mut facts.prs[0];
                (pr.ci, pr.checks, pr.checks_key) = (ci, checks, key.into());
                pr.checks_unfinished = unfinished;
                hold(Phase::Ci, &mut facts);
                let now = facts.trouble.hold.as_ref().unwrap();
                assert_eq!((&now.state, now.since), (&held.state, held.since), "{key}");
                assert_eq!(now.trouble.0[WEB].checks, held.trouble.0[WEB].checks);
                assert_eq!(facts.trouble.seq, 1, "{key}");
            }
            // Another check that fails meanwhile is new.
            let mut other = facts.clone();
            other.prs[0].checks = named(&["c"]);
            other.prs[0].checks_unfinished = true;
            hold(Phase::Ci, &mut other);
            assert_eq!(other.trouble.asked(), Some(2));
            let web = &other.trouble.hold.as_ref().unwrap().trouble.0[WEB];
            assert_eq!(web.checks, named(&["a", "b", "c"]));
            // All of them ended: what passed is gone, which asks nothing after **Leave it**.
            facts.prs[0].checks = named(&["a"]);
            hold(Phase::Ci, &mut facts);
            assert_eq!(facts.trouble.asked(), says.is_none().then_some(2));
            let web = &facts.trouble.hold.as_ref().unwrap().trouble.0[WEB];
            assert_eq!(web.checks, named(&["a"]));
        }
    }

    #[test]
    fn what_cleared_is_new_when_it_comes_back() {
        let mut facts = off(vec![PrFacts {
            conflict: true,
            ..failing()
        }]);
        hold(Phase::Ci, &mut facts);
        answer(&mut facts, GoAhead::LeaveIt);
        // Less than what was left does not ask.
        facts.prs[0].conflict = false;
        hold(Phase::Ci, &mut facts);
        assert_eq!((facts.trouble.asked(), facts.trouble.seq), (None, 1));
        facts.prs[0].conflict = true;
        hold(Phase::Ci, &mut facts);
        assert_eq!(facts.trouble.asked(), Some(2));
        // All of it cleared and came back: another hold.
        (facts.prs[0].ci, facts.prs[0].conflict) = (Ci::Passing, false);
        let (seen, _) = over(&facts);
        keep(&mut facts, &seen);
        facts.now = 500;
        facts.prs[0].ci = Ci::Failing;
        hold(Phase::Ci, &mut facts);
        let hold = facts.trouble.hold.as_ref().unwrap();
        assert_eq!((hold.since, facts.trouble.asked()), (500, Some(3)));
    }

    #[test]
    fn a_new_commit_ends_the_hold_and_its_trouble_asks_again() {
        for phase in [Phase::Ci, Phase::ReviewShip] {
            let mut facts = off(vec![failing()]);
            let green = PrEvidence {
                green: Some("h1".into()),
                ..PrEvidence::default()
            };
            facts.evidence.0.insert(WEB.into(), green);
            hold(phase, &mut facts);
            (facts.prs[0].head, facts.prs[0].ci) = ("h2".into(), Ci::Pending);
            let seen = see(&item("t", phase), &facts);
            assert_eq!(seen.hold_ended, Some(HoldEnd::NewCommit), "{phase:?}");
            assert_eq!(seen.record.hold, None);
            let to_ci = (Phase::Ci, MoveCause::NewHead);
            assert_eq!(seen.want, (phase == Phase::ReviewShip).then_some(to_ci));
            keep(&mut facts, &seen);
            facts.prs[0].ci = Ci::Failing;
            hold(Phase::Ci, &mut facts);
            assert_eq!(facts.trouble.asked(), Some(2));
        }
    }

    #[test]
    fn go_on_holds_for_the_commits_it_was_given_for() {
        let api = PrFacts {
            conflict: true,
            ..pr("api", 2, PrState::Open, Ci::Passing)
        };
        let mut facts = off(vec![failing(), api]);
        hold(Phase::Ci, &mut facts);
        answer(&mut facts, GoAhead::GoOn);
        // Its check runs again while the item waits for room.
        facts.prs[0].ci = Ci::Pending;
        let seen = see(&item("t", Phase::Ci), &facts);
        assert_eq!((seen.given.trouble.0.len(), seen.hold_ended), (2, None));
        assert_eq!(seen.evidence.0[WEB].checks["h1"], "t1");
        keep(&mut facts, &seen);
        // One new commit: only the other pull request goes back.
        facts.prs[0] = PrFacts {
            head: "h2".into(),
            ..failing()
        };
        let seen = see(&item("t", Phase::Ci), &facts);
        assert_eq!(seen.want, Some((Phase::Implement, MoveCause::Conflict)));
        assert!(seen.uncounted && seen.given.cleared);
        let given: Vec<_> = seen.given.trouble.0.keys().collect();
        assert_eq!(given, ["api#2"]);
        assert!(!seen.evidence.0.contains_key(WEB));
        keep(&mut facts, &seen);
        // Both new: the answer is over.
        facts.prs[1].head = "h2".into();
        hold(Phase::Ci, &mut facts);
        assert_eq!(facts.trouble.asked(), Some(2));
    }

    #[test]
    fn a_merge_under_way_leaves_the_hold_as_it_is() {
        let mut facts = off(vec![failing()]);
        hold(Phase::ReviewShip, &mut facts);
        let held = facts.trouble.clone();
        facts.decisions = vec![Decision {
            id: "d1".into(),
            kind: DecisionKind::Approve,
            open: true,
            merging: true,
            heads: vec![],
        }];
        for ask_first in [true, false] {
            facts.ask_first = ask_first;
            facts.prs[0].ci = Ci::Passing;
            let seen = see(&item("t", Phase::ReviewShip), &facts);
            assert_eq!((&seen.record, seen.hold_ended), (&held, None));
            assert_eq!((seen.want, seen.blocks), (None, HELD.into()));
        }
    }

    /// US5.1, FR-028: at once, also while the check runs again and after **Leave it**.
    #[test]
    fn on_returns_a_held_item_with_what_it_waited_for() {
        for left in [false, true] {
            let mut facts = off(vec![failing()]);
            hold(Phase::Ci, &mut facts);
            if left {
                answer(&mut facts, GoAhead::LeaveIt);
            }
            facts.prs[0].ci = Ci::Pending;
            facts.ask_first = false;
            let (seen, end) = over(&facts);
            assert_eq!(end, HoldEnd::SettingOn);
            assert_eq!(seen.want, Some((Phase::Implement, MoveCause::ChecksFailed)));
            assert!(seen.given.cleared && !seen.uncounted);
            go(&mut facts, seen);
            let given = facts.trouble.returned.clone().unwrap();
            assert_eq!(given.trouble.0[WEB].checks[0].name, "build");
            // US5.2, FR-029: OFF again keeps that fix; the next failure asks.
            facts.ask_first = true;
            let work = see(&item("t", Phase::Implement), &facts);
            assert_eq!((work.want, work.blocks.len()), (None, 0));
            assert_eq!(work.record.returned, Some(given));
            facts.reported_at = Some(10);
            facts.prs[0] = PrFacts {
                head: "h2".into(),
                ..failing()
            };
            assert_eq!(
                see(&item("t", Phase::Implement), &facts).judged,
                Judged::Accepted
            );
            hold(Phase::Ci, &mut facts);
        }
    }

    #[test]
    fn requested_changes_and_an_ending_are_told_as_that() {
        let mut facts = off(vec![failing()]);
        hold(Phase::Ci, &mut facts);
        let mut review = facts.clone();
        review.prs[0].changes_review = Some("r1".into());
        assert_eq!(over(&review).1, HoldEnd::ChangesRequested);
        facts.prs[0].state = PrState::Merged;
        let seen = see(&item("t", Phase::Ci), &facts);
        assert!(seen.ending.is_some());
        assert_eq!(seen.hold_ended, Some(HoldEnd::Ended));
    }

    /// SC-002: whatever is read, nothing returns without the user, and one question is open at most.
    #[test]
    fn with_off_nothing_returns_for_trouble_without_the_user() {
        seeds(400, |rng| {
            let mut facts = off(vec![failing(), pr("api", 2, PrState::Open, Ci::Pending)]);
            let phase = [Phase::Ci, Phase::ReviewShip][rng.below(2)];
            let mut last = 0;
            for step in 0..30 {
                facts.now += 1;
                let pr = &mut facts.prs[rng.below(2)];
                pr.ci = [Ci::Failing, Ci::Pending, Ci::Unknown, Ci::Passing][rng.below(4)];
                pr.checks_key = format!("t{}", rng.below(3));
                (pr.conflict, pr.conflict_unknown) =
                    [(true, false), (false, true), (false, false)][rng.below(3)];
                pr.facts_at = [5, 20][rng.below(2)];
                let seen = see(&item("t", phase), &facts);
                let returns = seen.want.is_some_and(|(to, _)| to == Phase::Implement);
                assert!(!returns, "step {step}: {facts:?}");
                assert_eq!(
                    seen.record.stopped().is_some(),
                    seen.blocks.contains(&BlockCause::GoAhead)
                );
                assert!(seen.record.seq <= last + 1, "one question a look");
                last = seen.record.seq;
                keep(&mut facts, &seen);
                if facts.trouble.asked().is_some() && rng.below(3) == 0 {
                    answer(&mut facts, GoAhead::LeaveIt);
                }
            }
        });
    }
}
