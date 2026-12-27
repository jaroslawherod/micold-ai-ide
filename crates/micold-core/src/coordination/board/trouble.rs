//! Failed checks and conflicts of an item's pull requests (#3072): what is wrong now, what its worker
//! was given of it, and what it still has to be told.

use super::*;

/// Whether the worker of an item fixes failed checks and conflicts without being asked: the user's
/// override of its coordinator's value.
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum AutoFix {
    /// As its coordinator says.
    #[default]
    Default,
    /// The worker fixes them.
    On,
    /// The user decides first.
    Off,
}

impl AutoFix {
    /// Its text in the store, on the wire and in the audit log.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::On => "on",
            Self::Off => "off",
        }
    }

    /// The value of `text`; one that is no name reads as the default.
    pub fn parse(text: Option<&str>) -> Self {
        match text {
            Some("on") => Self::On,
            Some("off") => Self::Off,
            _ => Self::Default,
        }
    }

    /// Whether the worker fixes them, when its coordinator's value is `coordinator`.
    pub fn in_force(self, coordinator: bool) -> bool {
        match self {
            Self::Default => coordinator,
            Self::On => true,
            Self::Off => false,
        }
    }
}

impl From<bool> for AutoFix {
    fn from(on: bool) -> Self {
        if on {
            Self::On
        } else {
            Self::Off
        }
    }
}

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

/// What the last return gave the worker.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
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

/// What the runtime remembers of the trouble of an item. A message told again after a crash is built
/// from it, not from a newer read.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct TroubleRecord {
    /// Counts what was told; never reset, so that no key comes twice.
    pub seq: u32,
    /// What the last return gave the worker.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub returned: Option<Given>,
    /// The last conflict told in IMPLEMENT.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub told: Option<ToldConflict>,
}

impl TroubleRecord {
    /// The item moved to `to` because of `cause`, with `trouble` there. A return keeps what it gives
    /// the worker; an accepted report and a rejection to TODO end what was given.
    pub fn moved(&mut self, to: Phase, cause: MoveCause, trouble: Trouble) {
        let returns = cause.is_return() && matches!(to, Phase::Plan | Phase::Implement);
        if !returns && !matches!(cause, MoveCause::Reported | MoveCause::RejectedToTodo) {
            return;
        }
        self.told = None;
        self.returned = (returns && !trouble.is_empty()).then_some(Given {
            trouble,
            cleared: true,
            by: None,
        });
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
    use super::super::tests::{item, pr, reported, tight, With};
    use super::*;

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
        facts.trouble.moved(to, cause, seen.trouble);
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
            assert_eq!(own.in_force(coordinator), in_force, "{own:?}");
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
        facts.trouble.moved(plan.0, plan.1, Trouble::default());
        assert_eq!(facts.trouble, TroubleRecord::default());
        facts.trouble.tell(given.trouble, false);
        let todo = (Phase::Todo, MoveCause::RejectedToTodo);
        facts.trouble.moved(todo.0, todo.1, Trouble::default());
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
}
