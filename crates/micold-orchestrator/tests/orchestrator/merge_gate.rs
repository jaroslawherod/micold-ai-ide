//! The approval gate over the SQL stores of both dialects (#2814 M3, T044 and T045).

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::{Arc, Mutex};

use micold_core::coordination::board::{
    DecidedPr, DecisionKind, Gate, MoveCause, Phase, PrResult, Ready,
};
use micold_core::coordination::pr_monitor::{Ci, PrDetails, PrState, ReviewLink};
use micold_core::fleet::record::TenantId;
use micold_core::trackers::github::GithubRepo;
use micold_orchestrator::coordination::board::Projects;
use micold_orchestrator::coordination::board_store::{Advanced, Loaded, Reads};
use micold_orchestrator::coordination::decisions_store::{
    DecideRefusal, NewDecision, StoredDecision,
};

use micold_core::coordination::hand_off::{HandOff, HandOffState};
use micold_core::coordination::message::{MessageKind, MessageStore, Outcome};
use micold_core::coordination::unit::{UnitId, UnitState};
use micold_core::fleet::store::UnitStore;
use micold_daemon::trackers::github_http::{GhRest, NoAnswer};
use micold_orchestrator::coordination::board::reported;
use micold_orchestrator::coordination::hand_offs_store::SqlHandOffsStore;
use micold_orchestrator::coordination::holds::OrderedBy;
use micold_orchestrator::coordination::merge_gate::{
    self, retry, run, Asked, GateEnv, Target, MAX_NOTE_BYTES,
};
use micold_orchestrator::coordination::operations::report_not_ready;
use micold_orchestrator::coordination::pr_monitors_store::Registered;
use micold_orchestrator::coordination::pr_watch::{end_done, PrEnv};
use micold_orchestrator::coordination::queue::{attempt_branch, next_branch};
use micold_orchestrator::workspaces::projects_store::RowChange;
use serde_json::{json, Value};

use super::board::{each, report_ms, World};

fn by(kind: DecisionKind, user: &str, head: &str) -> NewDecision {
    NewDecision {
        id: uuid::Uuid::new_v4().to_string(),
        kind,
        by: (kind != DecisionKind::Auto).then(|| (user.to_owned(), user.to_uppercase())),
        note: (!kind.merges()).then(|| "do it over".to_owned()),
        heads: vec![("repo".to_owned(), 12, head.to_owned())],
    }
}

impl World {
    /// A task in REVIEW/SHIP with pull request 12 at `h1`, and its monitor.
    pub(super) fn in_review(&self) -> (String, String) {
        self.reviewed(self.add("a", "one", None), 12)
    }

    /// Takes `task` to REVIEW/SHIP with pull request `number` at `h1`; the task and its monitor.
    pub(super) fn reviewed(&self, task: String, number: u64) -> (String, String) {
        self.planned(&task);
        let monitor = self.report(&task, number);
        self.read_at(&monitor, "h1", "", PrState::Open, Ci::Passing);
        assert_eq!(self.phase(&task), "review_ship");
        (task, monitor)
    }

    fn change<R>(&self, f: impl FnOnce(&mut Loaded) -> R) -> (R, Advanced) {
        self.change_at(self.now, f)
    }

    fn change_at<R>(&self, now: i64, f: impl FnOnce(&mut Loaded) -> R) -> (R, Advanced) {
        let projects = Projects::default();
        let reads = Reads {
            units: &self.units.units().unwrap(),
            selections: &projects.selections,
            registry: None,
            removed: None,
            lost: None,
            back: None,
            daemons: None,
            fresh: false,
            now,
        };
        self.queue.change(reads, f).unwrap()
    }

    fn decide(&self, task: &str, new: NewDecision) -> Result<(), DecideRefusal> {
        self.change(|b| b.decide(task, new, self.now)).0
    }

    pub(super) fn decisions(&self, task: &str) -> Vec<StoredDecision> {
        let board = self.queue.board(&[]).unwrap();
        board.decisions(task).cloned().collect()
    }
}

#[test]
fn the_first_decision_wins_and_only_for_the_commits_the_user_saw() {
    each(|w| {
        let (task, _) = w.in_review();
        let other = w.decide(&task, by(DecisionKind::Approve, "ann", "h0"));
        assert_eq!(other, Err(DecideRefusal::HeadsChanged));
        let mut none = by(DecisionKind::Approve, "ann", "h1");
        none.heads.clear();
        assert_eq!(w.decide(&task, none), Err(DecideRefusal::HeadsChanged));
        assert_eq!(w.decisions(&task), vec![]);

        w.decide(&task, by(DecisionKind::Approve, "ann", "h1"))
            .unwrap();
        assert_eq!(
            w.decide(&task, by(DecisionKind::RejectClose, "bob", "h1")),
            Err(DecideRefusal::AlreadyDecided {
                kind: DecisionKind::Approve,
                by: Some("ANN".to_owned()),
            })
        );
        let held = w.decisions(&task);
        assert_eq!(held.len(), 1);
        assert_eq!(held[0].by, Some(("ann".to_owned(), "ANN".to_owned())));
        assert!(held[0].decision.open);
        assert_eq!(w.phase(&task), "review_ship");

        let todo = w.add("a", "two", None);
        assert_eq!(
            w.decide(&todo, by(DecisionKind::Approve, "ann", "h1")),
            Err(DecideRefusal::NotInReview)
        );
        assert_eq!(
            w.decide("none", by(DecisionKind::Approve, "ann", "h1")),
            Err(DecideRefusal::NotFound)
        );
    });
}

/// FR-009, FR-035: a held item takes no decision that moves its work on, and merges nothing; one that waits
/// for its slot takes every decision and merges once it has it.
#[test]
fn an_item_on_hold_is_only_rejected_and_one_that_waits_is_decided_as_any() {
    each(|w| {
        let jaro = OrderedBy::User {
            user: "u1".into(),
            name: "jaro".into(),
        };
        let (task, _) = w.in_review();
        w.change(|b| assert!(b.hold(&task, &jaro, None, w.now)));
        for kind in [DecisionKind::Approve, DecisionKind::Changes] {
            let refused = w.decide(&task, by(kind, "ann", "h1"));
            assert_eq!(refused, Err(DecideRefusal::OnHold));
        }
        assert_eq!(retry(&w.env(), &task).unwrap_err().code, "on_hold");
        w.decide(&task, by(DecisionKind::RejectTodo, "ann", "h1"))
            .unwrap();
        w.change(|_| ());
        let item = w.queue.get(&task).unwrap().unwrap();
        assert!(item.on_hold() && item.phase_text() == "todo", "{item:?}");
    });
    each(|w| {
        let (task, _) = w.in_review();
        let jaro = OrderedBy::Coordinator {
            coordinator: "c1".into(),
        };
        w.decide(&task, by(DecisionKind::Approve, "ann", "h1"))
            .unwrap();
        w.change(|b| assert!(b.hold(&task, &jaro, None, w.now)));
        assert!(w.decisions(&task)[0].decision.open, "the approval is kept");
        let gate = || w.queue.board(&[]).unwrap().gate(&task);
        assert_eq!(gate(), Gate::OnHold);
        w.change(|b| assert!(b.resume(&task, w.now)));
        assert!(!matches!(gate(), Gate::OnHold));
        assert!(w.decisions(&task)[0].decision.open);
    });
}

#[test]
fn a_new_commit_voids_the_approval_and_keeps_its_results() {
    each(|w| {
        let (task, monitor) = w.in_review();
        w.decide(&task, by(DecisionKind::Approve, "ann", "h1"))
            .unwrap();
        w.change(|b| {
            b.edit_decision(&task, |d| {
                d.decision.heads[0].result = Some(PrResult::Refused);
            })
        });
        w.read_at(&monitor, "h2", "", PrState::Open, Ci::Pending);
        assert_eq!(w.phase(&task), "ci");
        let held = w.decisions(&task);
        assert_eq!(held[0].void.map(|(_, c)| c), Some(MoveCause::NewHead));
        assert_eq!(held[0].decision.heads[0].result, Some(PrResult::Refused));
        // It needs a new approval.
        w.read_at(&monitor, "h2", "", PrState::Open, Ci::Passing);
        assert_eq!(w.phase(&task), "review_ship");
        w.decide(&task, by(DecisionKind::Approve, "ann", "h2"))
            .unwrap();
        let open: Vec<bool> = w.decisions(&task).iter().map(|d| d.decision.open).collect();
        assert_eq!(open.iter().filter(|o| **o).count(), 1);
    });
}

#[test]
fn nothing_moves_or_voids_an_item_while_its_merge_is_under_way() {
    each(|w| {
        let (task, monitor) = w.in_review();
        w.decide(&task, by(DecisionKind::Approve, "ann", "h1"))
            .unwrap();
        w.change(|b| b.edit_decision(&task, |d| d.merging = Some((w.now, "repo#12".to_owned()))));
        w.read_at(&monitor, "h1", "t1", PrState::Open, Ci::Failing);
        assert_eq!(w.phase(&task), "review_ship");
        assert_eq!(w.decisions(&task)[0].void, None);
        // What was held applies when the request is over.
        w.change(|b| b.edit_decision(&task, |d| d.merging = None));
        assert_eq!(w.phase(&task), "implement");
        assert_eq!(
            w.decisions(&task)[0].void.map(|(_, c)| c),
            Some(MoveCause::ChecksFailed)
        );
    });
}

#[test]
fn a_users_decision_takes_the_place_of_an_automatic_one_without_a_claim() {
    each(|w| {
        w.require(false);
        let (task, _) = w.in_review();
        w.decide(&task, by(DecisionKind::Auto, "", "h1")).unwrap();
        w.change(|b| b.edit_decision(&task, |d| d.merging = Some((w.now, "repo#12".to_owned()))));
        assert_eq!(
            w.decide(&task, by(DecisionKind::Changes, "ann", "h1")),
            Err(DecideRefusal::AlreadyDecided {
                kind: DecisionKind::Auto,
                by: None,
            })
        );
        w.change(|b| b.edit_decision(&task, |d| d.merging = None));
        w.decide(&task, by(DecisionKind::Changes, "ann", "h1"))
            .unwrap();
        assert_eq!(w.phase(&task), "implement");
        assert!(w.decisions(&task).iter().all(|d| !d.decision.open));
    });
}

#[test]
fn a_rejected_item_ends_or_starts_over_with_its_plan_and_the_note() {
    each(|w| {
        let (task, _) = w.in_review();
        w.decide(&task, by(DecisionKind::RejectClose, "ann", "h1"))
            .unwrap();
        assert_eq!(w.phase(&task), "rejected");
        assert!(w.decisions(&task)[0].finished_at.is_some());
    });
    each(|w| {
        let (task, _) = w.in_review();
        w.decide(&task, by(DecisionKind::RejectTodo, "ann", "h1"))
            .unwrap();
        let t = w.queue.get(&task).unwrap().unwrap();
        assert!(t.place_in(Phase::Todo));
        assert_eq!((t.attempt, t.unit, t.reported_at), (2, None, None));
        assert_eq!(t.reject_note.as_deref(), Some("do it over"));
        assert!(!t.evidence.returned());
        assert!(w.queue.plan(&task).unwrap().is_some());
        // The next start plans again: the plan it had moves nothing on.
        w.change_at(w.now + 10, |b| {
            b.enter(&task, Phase::Plan, MoveCause::Started, w.now + 10);
        });
        assert_eq!(w.phase(&task), "plan");
    });
}

#[test]
fn the_first_approval_names_the_drafts_to_make_ready_once() {
    each(|w| {
        let (task, monitor) = w.in_review();
        let draft = PrDetails {
            draft: true,
            ..PrDetails::default()
        };
        w.store_read(&monitor, draft, "h1", Ci::Passing);
        w.decide(&task, by(DecisionKind::Approve, "ann", "h1"))
            .unwrap();
        let ready = |all: &[DecidedPr]| all[0].ready.clone();
        assert_eq!(
            ready(&w.decisions(&task)[0].decision.heads),
            Some(Ready::Due)
        );
    });
}

#[test]
fn the_reminder_is_due_once_in_a_stay_and_a_merge_past_the_gate_is_marked_once() {
    each(|w| {
        let (task, monitor) = w.in_review();
        let day = 24 * 3600;
        assert_eq!(w.change_at(w.now + day - 1, |_| ()).1.overdue.len(), 0);
        let due = w.change_at(w.now + day, |_| ()).1.overdue;
        assert_eq!(due, vec![task.clone()]);
        assert_eq!(w.change_at(w.now + day + 9, |_| ()).1.overdue.len(), 0);

        w.read_at(&monitor, "h1", "", PrState::Merged, Ci::Passing);
        assert_eq!(w.phase(&task), "handoff");
        let t = w.queue.get(&task).unwrap().unwrap();
        assert!(t.merged_without_approval);
        assert_eq!(w.change(|_| ()).1.unapproved.len(), 0);
    });
}

// The run over a fake GitHub (T044, T045).

/// A pull request of the fake GitHub.
#[derive(Clone)]
struct Pull {
    head: &'static str,
    state: &'static str,
    ci: &'static str,
    draft: bool,
    mergeable: &'static str,
    merge_state: &'static str,
    review: Value,
}

impl Default for Pull {
    fn default() -> Self {
        Self {
            head: "h1",
            state: "OPEN",
            ci: "SUCCESS",
            draft: false,
            mergeable: "MERGEABLE",
            merge_state: "CLEAN",
            review: Value::Null,
        }
    }
}

type Answer = Result<(u16, Value), NoAnswer>;

/// GitHub with pull requests by repository and number. Each request is kept, and `before` runs with
/// its method and path first: a test acts between two steps of the gate there.
#[derive(Default)]
pub(super) struct Hub {
    pulls: Mutex<BTreeMap<(String, u64), Pull>>,
    sent: Mutex<Vec<String>>,
    /// The next answer to a merge request; the merge itself happens unless it is a refusal.
    merge: Mutex<Option<Answer>>,
    unreadable: AtomicBool,
    ready_fails: AtomicBool,
    /// Every request with this REST method is answered with this status.
    fails: Mutex<Option<(&'static str, u16)>>,
    settings: Mutex<Value>,
}

pub(super) type Before<'a> = &'a dyn Fn(&str, &str);

struct Sender<'a> {
    hub: Arc<Hub>,
    before: Before<'a>,
}

impl Hub {
    pub(super) fn with(pulls: &[(&str, u64)]) -> Arc<Self> {
        let hub = Self::default();
        for (repository, number) in pulls {
            hub.set(repository, *number, |_| ());
        }
        Arc::new(hub)
    }

    fn set(&self, repository: &str, number: u64, change: impl FnOnce(&mut Pull)) {
        let mut pulls = self.pulls.lock().unwrap();
        change(pulls.entry((repository.to_owned(), number)).or_default());
    }

    /// The requests that change something.
    fn writes(&self) -> Vec<String> {
        let sent = self.sent.lock().unwrap();
        sent.iter()
            .filter(|s| !s.starts_with("GET") && *s != "READ")
            .cloned()
            .collect()
    }

    pub(super) fn merges(&self) -> usize {
        self.writes()
            .iter()
            .filter(|s| s.starts_with("PUT"))
            .count()
    }

    fn graphql(&self, body: &Value) -> Answer {
        let text = body["query"].as_str().unwrap();
        if let Some(id) = body["variables"]["id"].as_str() {
            self.sent.lock().unwrap().push(format!("READY {id}"));
            if self.ready_fails.load(Ordering::SeqCst) {
                return Ok((200, json!({"errors": [{"message": "not allowed"}]})));
            }
            let (repository, number) = id.split_once('#').unwrap();
            self.set(repository, number.parse().unwrap(), |p| {
                (p.draft, p.merge_state) = (false, "CLEAN");
            });
            return Ok((200, json!({"data": {}})));
        }
        self.sent.lock().unwrap().push("READ".to_owned());
        if self.unreadable.load(Ordering::SeqCst) {
            return Err(NoAnswer);
        }
        if let Some(number) = body["variables"]["number"].as_u64() {
            let name = body["variables"]["name"].as_str().unwrap();
            let pull = self.pulls.lock().unwrap()[&(name.to_owned(), number)].clone();
            return Ok((
                200,
                json!({"data": {"repository": {"pullRequest":
                    {"id": format!("{name}#{number}"), "isDraft": pull.draft}}}}),
            ));
        }
        let pulls = self.pulls.lock().unwrap();
        let of = |(name, number): &(String, u64)| {
            text.contains(&format!("name: \"{name}\""))
                && text.contains(&format!("number: {number})"))
        };
        let pull = pulls.iter().find(|(key, _)| of(key)).unwrap().1;
        Ok((
            200,
            json!({"data": {"pr0": {"pullRequest": {
                "state": pull.state, "merged": pull.state == "MERGED", "headRefOid": pull.head,
                "isDraft": pull.draft, "mergeable": pull.mergeable,
                "mergeStateStatus": pull.merge_state, "reviewDecision": pull.review,
                "commits": {"nodes": [{"commit": {"statusCheckRollup": {"state": pull.ci,
                    "contexts": {"nodes": [{"__typename": "StatusContext", "context": "build",
                        "state": pull.ci}]}}}}]},
            }}}}),
        ))
    }
}

impl GhRest for Sender<'_> {
    fn send(&self, method: &str, path: &str, body: Option<&Value>) -> Answer {
        (self.before)(method, path);
        if path == "graphql" {
            return self.hub.graphql(body.unwrap());
        }
        let mut line = format!("{method} {path}");
        if let Some(body) = body.filter(|_| method == "PUT") {
            line.push_str(&format!(" {} {}", body["sha"], body["merge_method"]).replace('"', ""));
        }
        self.hub.sent.lock().unwrap().push(line);
        let fails = *self.hub.fails.lock().unwrap();
        if let Some((_, status)) = fails.filter(|(failing, _)| *failing == method) {
            return Ok((status, json!({"message": "Not Found"})));
        }
        let mut parts = path.split('/').skip(2);
        let repository = parts.next().unwrap();
        let number: Option<u64> = parts.nth(1).and_then(|n| n.parse().ok());
        match (method, number) {
            ("PUT", Some(number)) => {
                let answer = self.hub.merge.lock().unwrap().take();
                if !matches!(&answer, Some(Ok((400..=499, _)))) {
                    self.hub.set(repository, number, |p| p.state = "MERGED");
                }
                answer.unwrap_or(Ok((200, json!({"merged": true}))))
            }
            ("PATCH", Some(number)) => {
                self.hub.set(repository, number, |p| p.state = "CLOSED");
                Ok((200, json!({})))
            }
            _ => Ok((200, self.hub.settings.lock().unwrap().clone())),
        }
    }
}

impl World {
    /// One run of the gate at `clock`, with its audit entries as `actor action detail`.
    pub(super) fn gate_at(
        &self,
        hub: &Arc<Hub>,
        clock: &AtomicI64,
        before: Before<'_>,
    ) -> Vec<String> {
        self.gate_by(hub, &|| clock.load(Ordering::SeqCst), before)
    }

    pub(super) fn gate_by(
        &self,
        hub: &Arc<Hub>,
        clock: &dyn Fn() -> i64,
        before: Before<'_>,
    ) -> Vec<String> {
        let entries = Mutex::new(Vec::new());
        let target = |_: &str, label: &str| {
            let url = format!("https://github.com/octo/{label}");
            Ok(Target {
                repo: GithubRepo::from_remote_url(&url).unwrap(),
                gh: Box::new(Sender {
                    hub: hub.clone(),
                    before,
                }),
            })
        };
        let env = GateEnv {
            queue: self.env(),
            prs: &self.prs,
            clock,
            target: &target,
            audit: &|actor, action, _, detail| {
                let line = format!("{actor} {action} {detail}");
                entries.lock().unwrap().push(line);
            },
        };
        run(&env, &Mutex::new(())).unwrap();
        entries.into_inner().unwrap()
    }

    pub(super) fn gate(&self, hub: &Arc<Hub>) -> Vec<String> {
        self.gate_after(hub, 0)
    }

    /// One run of the gate `seconds` from now.
    fn gate_after(&self, hub: &Arc<Hub>, seconds: i64) -> Vec<String> {
        self.gate_at(hub, &AtomicI64::new(self.now + seconds), &|_, _| ())
    }

    fn pr_env(&self) -> PrEnv<'_> {
        PrEnv {
            prs: &self.prs,
            messages: &self.messages,
            units: &*self.units,
            now: self.now,
            facts: &micold_orchestrator::coordination::operations::judge_report::NoFacts,
        }
    }

    /// The bodies of the `returned` events, oldest first.
    fn returns(&self) -> Vec<Value> {
        let all = self.messages.list("c1").unwrap();
        all.iter()
            .filter(|(m, _)| m.message.event_type.as_deref() == Some("returned"))
            .map(|(m, _)| serde_json::from_str(&m.message.body).unwrap())
            .collect()
    }

    /// Reads the open pull request `monitor` at `head` with these details.
    fn read_with(&self, monitor: &str, head: &str, details: PrDetails) {
        self.store_read(monitor, details, head, Ci::Passing);
        self.advance();
    }
}

impl World {
    /// What user `ann` decides about `task`, with its audit entry.
    pub(super) fn asks(
        &self,
        task: &str,
        kind: DecisionKind,
        head: &str,
    ) -> Result<String, String> {
        let entry = Mutex::new(String::new());
        let audit = |actor: &str, action: &str, _: &str, detail: &str| {
            *entry.lock().unwrap() = format!("{actor} {action} {detail}");
        };
        let asked = Asked {
            kind,
            by: ("ann".to_owned(), "Ann".to_owned()),
            note: (!kind.merges()).then(|| "do it over".to_owned()),
            heads: vec![("repo".to_owned(), 12, head.to_owned())],
        };
        merge_gate::decide(&self.env(), &audit, task, asked).map_err(|e| e.code)?;
        Ok(entry.into_inner().unwrap())
    }

    /// User `ann` withdraws the approval of `task`, with its audit entry.
    pub(super) fn withdraws(&self, task: &str) -> Result<String, String> {
        let entry = Mutex::new(String::new());
        let audit = |actor: &str, action: &str, _: &str, detail: &str| {
            *entry.lock().unwrap() = format!("{actor} {action} {detail}");
        };
        merge_gate::withdraw(&self.env(), &audit, task, "ann").map_err(|e| e.code)?;
        Ok(entry.into_inner().unwrap())
    }

    /// Whether project "a" needs an approval.
    pub(super) fn require(&self, required: bool) {
        let change = RowChange {
            require_approval: Some(required),
            ..RowChange::default()
        };
        self.projects.update("a", &change).unwrap();
    }

    /// A task in REVIEW/SHIP with pull request 12 in "repo" and 1 in "api".
    fn in_review_of_two(&self) -> String {
        let task = self.add("a", "one", None);
        let unit = self.planned(&task);
        let mut monitors = Vec::new();
        for (repository, number) in [("repo", 12), ("api", 1)] {
            let made = self
                .prs
                .register("c1", "a", repository, number, Some(&unit), self.now)
                .unwrap();
            let Registered::Monitor(m) = made else {
                panic!("watched elsewhere");
            };
            monitors.push(m.id);
        }
        reported(&self.env(), &unit, report_ms()).unwrap();
        for m in monitors {
            self.read_at(&m, "h1", "", PrState::Open, Ci::Passing);
        }
        assert_eq!(self.phase(&task), "review_ship");
        task
    }

    fn unit_state(&self, unit: &str) -> UnitState {
        let units = self.units.units().unwrap();
        let unit = units.iter().find(|u| u.record.id.as_str() == unit);
        unit.unwrap().record.state
    }

    /// The hand-off of `task`, which is merged or reported, comes to its end, and with it `unit`; until then the unit stays (#3060).
    fn ends_with_its_hand_off(&self, hub: &Arc<Hub>, task: &str, unit: &str) {
        let before = self.unit_state(unit);
        assert_ne!(before, UnitState::Done, "its hand-off is open");
        let store = SqlHandOffsStore::new(self.db.clone(), TenantId::default());
        let open = store.get(task).unwrap().expect("a hand-off");
        let state = HandOffState::Ended;
        let ended = HandOff {
            state,
            ..open.clone()
        };
        assert!(store.change(task, &open, &ended).unwrap());
        // The board's tick: the task is Done now.
        self.advance();
        assert_eq!(self.phase(task), "done");
        assert_eq!(self.gate(hub), [""; 0], "it merged nothing");
        assert_eq!(self.unit_state(unit), UnitState::Done);
    }
}

const MERGED: &str = "PUT repos/octo/repo/pulls/12/merge h1 squash";

#[test]
fn an_approved_item_merges_once_at_the_approved_head_and_its_unit_is_closed() {
    each(|w| {
        let hub = Hub::with(&[("repo", 12)]);
        let (task, _) = w.in_review();
        let unit = w.queue.get(&task).unwrap().unwrap().unit.unwrap();
        assert_eq!(w.gate(&hub), [""; 0], "nothing without an approval");
        assert_eq!(hub.writes(), [""; 0]);
        assert_eq!(
            w.asks(&task, DecisionKind::Approve, "h0"),
            Err("heads_changed".to_owned())
        );
        let entry = w.asks(&task, DecisionKind::Approve, "h1").unwrap();
        assert_eq!(entry, "ann item.approved repo#12@h1");
        assert_eq!(w.gate(&hub), ["ann item.merged repo#12@h1 approved"]);
        assert_eq!(w.phase(&task), "handoff");
        w.ends_with_its_hand_off(&hub, &task, &unit);
        assert_eq!(hub.writes(), [MERGED]);
        let t = w.queue.get(&task).unwrap().unwrap();
        assert!(!t.merged_without_approval);
        assert_eq!(w.events("item_decided").len(), 1);
        assert_eq!(w.events("merged_without_approval").len(), 0);
    });
}

/// #2915 FR-035: an item that is done is over for its worker, whoever merged it, and also when there
/// was nothing to merge, once its hand-off is over; one that is open keeps its worker's unit.
#[test]
fn the_unit_of_every_item_that_is_done_is_closed() {
    each(|w| {
        let hub = Hub::with(&[("repo", 12)]);
        let (task, monitor) = w.in_review();
        let unit = w.queue.get(&task).unwrap().unwrap().unit.unwrap();
        w.gate(&hub);
        assert_eq!(w.unit_state(&unit), UnitState::Running, "it waits");
        w.read_at(&monitor, "h1", "", PrState::Merged, Ci::Passing);
        w.advance();
        assert_eq!(w.phase(&task), "handoff");
        assert_eq!(w.gate(&hub), [""; 0], "it merged nothing");
        w.ends_with_its_hand_off(&hub, &task, &unit);
        assert_eq!(hub.writes(), [""; 0]);
    });
    each(|w| {
        let hub = Hub::with(&[]);
        let task = w.add("a", "one", None);
        w.planned(&task);
        let unit = w.queue.get(&task).unwrap().unwrap().unit.unwrap();
        w.message(MessageKind::Done, &unit, Some(Outcome::Succeeded), vec![]);
        w.advance();
        assert_eq!(w.phase(&task), "handoff");
        w.gate(&hub);
        w.ends_with_its_hand_off(&hub, &task, &unit);
    });
    // A worker that failed after its pull request was merged is over too.
    each(|w| {
        let hub = Hub::with(&[("repo", 12)]);
        let (task, monitor) = w.in_review();
        let unit = w.queue.get(&task).unwrap().unwrap().unit.unwrap();
        w.units
            .set_state(&UnitId::new(&unit), UnitState::Failed)
            .unwrap();
        w.gate(&hub);
        assert_eq!(w.unit_state(&unit), UnitState::Failed, "its item is open");
        w.read_at(&monitor, "h1", "", PrState::Merged, Ci::Passing);
        w.advance();
        w.gate(&hub);
        w.ends_with_its_hand_off(&hub, &task, &unit);
    });
}

#[test]
fn a_decision_needs_a_note_and_the_second_one_hears_of_the_first() {
    each(|w| {
        let (task, _) = w.in_review();
        let ask = |note: Option<String>| {
            let asked = Asked {
                kind: DecisionKind::Changes,
                by: ("bob".to_owned(), "Bob".to_owned()),
                note,
                heads: vec![("repo".to_owned(), 12, "h1".to_owned())],
            };
            merge_gate::decide(&w.env(), &|_, _, _, _| (), &task, asked).unwrap_err()
        };
        assert_eq!(ask(None).code, "note_required");
        assert_eq!(ask(Some("  ".to_owned())).code, "note_required");
        assert_eq!(ask(Some("x".repeat(16 * 1024 + 1))).code, "too_large");
        w.asks(&task, DecisionKind::Approve, "h1").unwrap();
        let late = ask(Some("no".to_owned()));
        assert_eq!(late.code, "already_decided");
        assert!(late.message.contains("Ann") && late.message.contains("approve"));
    });
}

#[test]
fn the_note_of_requested_changes_reaches_the_worker() {
    each(|w| {
        let (task, _) = w.in_review();
        w.asks(&task, DecisionKind::Changes, "h1").unwrap();
        assert_eq!(w.phase(&task), "implement");
        let all = w.messages.list("c1").unwrap();
        let returned = all
            .iter()
            .find(|(m, _)| m.message.event_type.as_deref() == Some("returned"))
            .unwrap();
        assert!(returned.0.message.to_session.is_some());
        let body: Value = serde_json::from_str(&returned.0.message.body).unwrap();
        assert_eq!(body["note"], "do it over");
        assert_eq!(w.events("item_decided").len(), 1);
    });
}

#[test]
fn a_rejected_item_has_its_pull_request_and_unit_closed_and_starts_over_on_a_new_branch() {
    for kind in [DecisionKind::RejectClose, DecisionKind::RejectTodo] {
        each(|w| {
            let hub = Hub::with(&[("repo", 12)]);
            let (task, _) = w.in_review();
            let unit = w.queue.get(&task).unwrap().unwrap().unit.unwrap();
            w.asks(&task, kind, "h1").unwrap();
            assert_eq!(w.gate(&hub), ["ann item.pr_closed repo#12"]);
            assert_eq!(hub.writes(), ["PATCH repos/octo/repo/pulls/12"]);
            assert_eq!(w.unit_state(&unit), UnitState::Done);
            assert_eq!(w.gate(&hub), [""; 0]);
            assert_eq!(hub.writes().len(), 1, "once");
        });
    }
    assert_eq!(attempt_branch("ab12-3", 1), "task-ab12");
    assert_eq!(attempt_branch("ab12-3", 2), "task-ab12-2");
}

/// #3060 FR-013: a task that was not ready first is on a later start of the same attempt; sending it back
/// closes the worker of that one.
#[test]
fn a_task_that_was_not_ready_before_is_sent_back_with_its_last_worker() {
    each(|w| {
        let hub = Hub::with(&[("repo", 12)]);
        let task = w.add("a", "one", None);
        let first = w.start(&task);
        let of_unit = |id: &str| {
            let mut all = w.units.units().unwrap().into_iter();
            all.find(|u| u.record.id.as_str() == id).unwrap()
        };
        let missing = vec!["a goal".to_owned()];
        report_not_ready::run(&w.env(), &of_unit(&first), missing).unwrap();
        assert_eq!(w.phase(&task), "todo");
        // The units of this world are not in the store that closed it.
        w.units
            .set_state(&UnitId::new(&first), UnitState::Done)
            .unwrap();
        let next = || {
            let task = w.queue.get(&task).unwrap().unwrap();
            next_branch(&task, &w.units.units().unwrap())
        };
        assert_eq!(next(), format!("{}-r2", attempt_branch(&task, 1)));
        let last = w.planned(&task);
        let monitor = w.report(&task, 12);
        w.read_at(&monitor, "h1", "", PrState::Open, Ci::Passing);
        w.asks(&task, DecisionKind::RejectTodo, "h1").unwrap();
        assert_eq!(w.gate(&hub), ["ann item.pr_closed repo#12"]);
        assert_eq!(w.unit_state(&last), UnitState::Done);
        assert_eq!(next(), attempt_branch(&task, 2));
    });
}

#[test]
fn the_fresh_read_decides_and_the_setting_and_the_rule_make_four_rows() {
    // Setting on, rule present, approved; then the merges and the state GitHub is in.
    let rows = [
        (true, false, false, 0),
        (true, false, true, 1),
        (true, true, false, 0),
        (true, true, true, 0),
        (false, true, false, 0),
        (false, false, false, 1),
    ];
    for (on, rule, approve, merges) in rows {
        for blocked in [false, true] {
            each(|w| {
                let hub = Hub::with(&[("repo", 12)]);
                let (task, _) = w.in_review();
                w.require(on);
                if approve {
                    w.asks(&task, DecisionKind::Approve, "h1").unwrap();
                }
                // Only GitHub knows of the rule yet.
                let held = |p: &mut Pull| {
                    if blocked {
                        p.merge_state = "BLOCKED";
                    } else {
                        p.review = json!("REVIEW_REQUIRED");
                    }
                };
                if rule {
                    hub.set("repo", 12, held);
                }
                w.gate(&hub);
                assert_eq!(
                    hub.merges(),
                    merges,
                    "on={on} rule={rule} approve={approve}"
                );
                let decision = w.decisions(&task).into_iter().next();
                if rule && approve {
                    assert!(decision.unwrap().decision.open, "it keeps its approval");
                } else if !on && merges == 1 {
                    assert_eq!(decision.unwrap().decision.kind, DecisionKind::Auto);
                }
                if rule && (approve || !on) {
                    assert_eq!(w.phase(&task), "review_ship");
                    hub.set("repo", 12, |p| *p = Pull::default());
                    // The poller reads that it is clear.
                    let open = w.prs.open().unwrap();
                    w.read_at(&open[0].id, "h1", "", PrState::Open, Ci::Passing);
                    w.gate(&hub);
                    w.gate(&hub);
                    assert_eq!(hub.merges(), 1);
                    assert_eq!(w.phase(&task), "handoff");
                }
            });
        }
    }
}

#[test]
fn an_automatic_merge_names_the_setting_and_waits_for_the_dependency_and_the_checks() {
    each(|w| {
        w.require(false);
        let hub = Hub::with(&[("repo", 12), ("repo", 13)]);
        let (first, _) = w.in_review();
        hub.set("repo", 12, |p| p.ci = "PENDING");
        assert_eq!(w.gate(&hub), [""; 0], "the fresh read says pending");
        assert_eq!(hub.merges(), 0);
        hub.set("repo", 12, |p| p.ci = "SUCCESS");
        let open = w.prs.open().unwrap();
        w.read_at(&open[0].id, "h1", "", PrState::Open, Ci::Passing);
        assert_eq!(
            w.gate(&hub),
            ["micold item.merged repo#12@h1 setting: approval before merge is off source=project:a"]
        );
        assert_eq!(w.phase(&first), "handoff");
        assert_eq!(w.gate(&hub), [""; 0]);
    });
}

#[test]
fn switching_the_approval_on_stops_what_is_not_claimed_and_records_what_is_under_way() {
    each(|w| {
        w.require(false);
        let hub = Hub::with(&[("repo", 12)]);
        let (task, _) = w.in_review();
        // Before the claim: the switch comes with the fresh read.
        let clock = AtomicI64::new(w.now);
        w.gate_at(&hub, &clock, &|_, path| {
            if path == "graphql" {
                w.require(true);
            }
        });
        assert_eq!(hub.merges(), 0);
        assert_eq!(w.phase(&task), "review_ship");
        // After it: the request is on its way.
        w.require(false);
        w.gate_at(&hub, &clock, &|method, _| {
            if method == "PUT" {
                w.require(true);
            }
        });
        assert_eq!(hub.merges(), 1);
        assert_eq!(w.phase(&task), "handoff");
        let t = w.queue.get(&task).unwrap().unwrap();
        assert!(!t.merged_without_approval);
    });
}

#[test]
fn a_check_that_fails_under_the_claim_moves_nothing_until_the_merge_is_read() {
    each(|w| {
        let hub = Hub::with(&[("repo", 12)]);
        let (task, monitor) = w.in_review();
        w.asks(&task, DecisionKind::Approve, "h1").unwrap();
        let clock = AtomicI64::new(w.now);
        w.gate_at(&hub, &clock, &|method, _| {
            if method == "PUT" {
                w.read_at(&monitor, "h1", "t1", PrState::Open, Ci::Failing);
                assert_eq!(w.phase(&task), "review_ship");
            }
        });
        assert_eq!(w.phase(&task), "handoff");
    });
}

#[test]
fn a_request_older_than_twenty_seconds_is_not_sent_and_the_next_run_starts_again() {
    each(|w| {
        let hub = Hub::with(&[("repo", 12)]);
        let (task, _) = w.in_review();
        w.asks(&task, DecisionKind::Approve, "h1").unwrap();
        // The process stands still right after it claimed the merge.
        let clock = || {
            let claimed = w.decisions(&task).iter().any(|d| d.merging.is_some());
            w.now + if claimed { 21 } else { 0 }
        };
        w.gate_by(&hub, &clock, &|_, _| ());
        assert_eq!(hub.merges(), 0);
        let held = &w.decisions(&task)[0];
        assert_eq!(held.merging, None);
        assert_eq!(held.error, None, "GitHub did not fail");
        assert_eq!(held.decision.heads[0].tries, None);
        w.gate_after(&hub, 22);
        assert_eq!(hub.merges(), 1, "the wait was the claim");
    });
}

/// A GitHub that takes 21 to 30 seconds for each read must not hold a merge back for ever.
#[test]
fn a_slow_github_does_not_use_up_the_claim() {
    each(|w| {
        let hub = Hub::with(&[("repo", 12)]);
        let (task, _) = w.in_review();
        w.asks(&task, DecisionKind::Approve, "h1").unwrap();
        let clock = AtomicI64::new(w.now);
        w.gate_at(&hub, &clock, &|method, _| {
            if method == "GET" {
                clock.fetch_add(25, Ordering::SeqCst);
            }
        });
        assert_eq!(hub.merges(), 1);
        assert_eq!(w.phase(&task), "handoff");
    });
}

#[test]
fn a_second_run_sends_nothing_while_the_first_one_holds_the_claim() {
    each(|w| {
        let hub = Hub::with(&[("repo", 12)]);
        let (task, _) = w.in_review();
        w.asks(&task, DecisionKind::Approve, "h1").unwrap();
        let clock = AtomicI64::new(w.now);
        w.gate_at(&hub, &clock, &|method, _| {
            if method == "PUT" {
                // Another process, in the middle of the request.
                w.gate(&hub);
            }
        });
        assert_eq!(hub.merges(), 1);
        assert_eq!(w.phase(&task), "handoff");
    });
}

#[test]
fn a_stale_claim_is_taken_over_by_a_read_and_a_merge_is_never_repeated() {
    // Whether the request got through before the restart, and whether the item still may merge.
    for (merged, head, merges) in [(true, "h1", 0), (false, "h1", 1), (false, "h2", 0)] {
        each(|w| {
            let hub = Hub::with(&[("repo", 12)]);
            let (task, _) = w.in_review();
            w.asks(&task, DecisionKind::Approve, "h1").unwrap();
            let claim = Some((w.now, "repo#12".to_owned()));
            w.change(|b| b.edit_decision(&task, |d| d.merging = claim));
            hub.set("repo", 12, |p| {
                p.head = head;
                p.state = if merged { "MERGED" } else { "OPEN" };
            });
            w.gate_at(&hub, &AtomicI64::new(w.now + 59), &|_, _| ());
            assert_eq!(*hub.sent.lock().unwrap(), [""; 0], "still held");
            let later = AtomicI64::new(w.now + 60);
            w.gate_at(&hub, &later, &|_, _| ());
            w.gate_at(&hub, &later, &|_, _| ());
            assert_eq!(hub.merges(), merges);
            let phase = if head == "h2" { "ci" } else { "handoff" };
            assert_eq!(w.phase(&task), phase);
            assert!(!w.queue.get(&task).unwrap().unwrap().merged_without_approval);
        });
    }
}

#[test]
fn a_stale_claim_is_read_when_the_poller_saw_the_merge_first() {
    each(|w| {
        let hub = Hub::with(&[("repo", 12)]);
        let (task, monitor) = w.in_review();
        w.asks(&task, DecisionKind::Approve, "h1").unwrap();
        let claim = Some((w.now, "repo#12".to_owned()));
        w.change(|b| b.edit_decision(&task, |d| d.merging = claim));
        w.read_at(&monitor, "h1", "", PrState::Merged, Ci::Passing);
        assert_eq!(w.phase(&task), "review_ship", "held");
        let entries = w.gate_at(&hub, &AtomicI64::new(w.now + 60), &|_, _| ());
        assert_eq!(entries, ["ann item.merged repo#12@h1 approved"]);
        assert_eq!(w.phase(&task), "handoff");
        assert_eq!(hub.merges(), 0);
    });
}

#[test]
fn an_item_stays_held_while_github_cannot_be_read_after_the_request() {
    each(|w| {
        let hub = Hub::with(&[("repo", 12)]);
        let (task, _) = w.in_review();
        w.asks(&task, DecisionKind::Approve, "h1").unwrap();
        w.gate_at(&hub, &AtomicI64::new(w.now), &|method, _| {
            if method == "PUT" {
                hub.unreadable.store(true, Ordering::SeqCst);
            }
        });
        let held = &w.decisions(&task)[0];
        assert!(held.merging.is_some());
        assert_eq!(held.error.as_deref(), Some("unavailable"));
        assert_eq!(w.phase(&task), "review_ship");
        hub.unreadable.store(false, Ordering::SeqCst);
        w.gate_at(&hub, &AtomicI64::new(w.now + 60), &|_, _| ());
        assert_eq!(w.phase(&task), "handoff");
        assert_eq!(hub.merges(), 1);
    });
}

#[test]
fn a_refused_merge_keeps_the_approval_and_is_sent_again_only_for_new_facts_or_on_retry() {
    each(|w| {
        let hub = Hub::with(&[("repo", 12)]);
        let (task, _) = w.in_review();
        assert_eq!(retry(&w.env(), &task).unwrap_err().code, "not_approved");
        assert_eq!(retry(&w.env(), "none").unwrap_err().code, "not_found");
        w.asks(&task, DecisionKind::Approve, "h1").unwrap();
        let refuse = || {
            let refusal = json!({"message": "Resource not accessible"});
            *hub.merge.lock().unwrap() = Some(Ok((403, refusal)));
        };
        refuse();
        w.gate(&hub);
        w.gate(&hub);
        assert_eq!(hub.merges(), 1);
        let held = &w.decisions(&task)[0];
        assert!(held.decision.open);
        let reason = held.decision.heads[0].reason.as_deref();
        assert_eq!(reason, Some("Resource not accessible"));
        retry(&w.env(), &task).unwrap();
        w.gate(&hub);
        assert_eq!(hub.merges(), 2);
        assert_eq!(w.phase(&task), "handoff");
    });
}

#[test]
fn a_lost_answer_is_settled_by_the_read_and_a_moved_base_is_tried_again() {
    let moved = json!({"message": "Base branch was modified. Review and try the merge again."});
    for (answer, merges) in [(Err(NoAnswer), 1), (Ok((405, moved)), 2)] {
        each(|w| {
            let hub = Hub::with(&[("repo", 12)]);
            let (task, _) = w.in_review();
            w.asks(&task, DecisionKind::Approve, "h1").unwrap();
            *hub.merge.lock().unwrap() = Some(answer.clone());
            w.gate(&hub);
            w.gate_after(&hub, 10);
            assert_eq!(hub.merges(), merges);
            assert_eq!(w.phase(&task), "handoff");
        });
    }
}

#[test]
fn the_merge_method_is_the_first_the_repository_allows() {
    for (settings, method) in [
        (
            json!({"allow_squash_merge": true, "allow_merge_commit": true}),
            "squash",
        ),
        (
            json!({"allow_squash_merge": false, "allow_merge_commit": true}),
            "merge",
        ),
        (
            json!({"allow_squash_merge": false, "allow_rebase_merge": true}),
            "rebase",
        ),
    ] {
        each(|w| {
            let hub = Hub::with(&[("repo", 12)]);
            *hub.settings.lock().unwrap() = settings.clone();
            let (task, _) = w.in_review();
            w.asks(&task, DecisionKind::Approve, "h1").unwrap();
            w.gate(&hub);
            assert!(hub.writes()[0].ends_with(method));
        });
    }
}

#[test]
fn one_pull_request_merges_and_a_conflict_of_the_other_returns_the_item() {
    each(|w| {
        let hub = Hub::with(&[("repo", 12), ("api", 1)]);
        let task = w.in_review_of_two();
        let mut new = by(DecisionKind::Approve, "ann", "h1");
        new.heads.push(("api".to_owned(), 1, "h1".to_owned()));
        w.decide(&task, new).unwrap();
        w.gate_at(&hub, &AtomicI64::new(w.now), &|method, _| {
            if method == "PUT" {
                hub.set("repo", 12, |p| p.mergeable = "CONFLICTING");
            }
        });
        assert_eq!(hub.writes(), ["PUT repos/octo/api/pulls/1/merge h1 squash"]);
        assert_eq!(w.phase(&task), "implement");
        let held = &w.decisions(&task)[0];
        assert_eq!(held.void.map(|(_, c)| c), Some(MoveCause::Conflict));
        assert!(!w.queue.get(&task).unwrap().unwrap().merged_without_approval);
        w.gate(&hub);
        assert_eq!(hub.merges(), 1);
    });
}

#[test]
fn the_first_approval_makes_each_draft_ready_once_and_no_draft_is_merged() {
    each(|w| {
        let hub = Hub::with(&[("repo", 12)]);
        hub.set("repo", 12, |p| p.draft = true);
        hub.ready_fails.store(true, Ordering::SeqCst);
        let (task, monitor) = w.in_review();
        let draft = PrDetails {
            draft: true,
            ..PrDetails::default()
        };
        w.store_read(&monitor, draft, "h1", Ci::Passing);
        w.asks(&task, DecisionKind::Approve, "h1").unwrap();
        w.gate(&hub);
        let ready = |w: &World| w.decisions(&task)[0].decision.heads[0].ready.clone();
        assert_eq!(ready(&w), Some(Ready::Failed("not allowed".to_owned())));
        assert!(w.decisions(&task)[0].decision.open, "the approval stays");
        assert_eq!(hub.writes(), ["READY repo#12"], "no merge of a draft");
        hub.ready_fails.store(false, Ordering::SeqCst);
        assert_eq!(
            w.gate_after(&hub, 10),
            [
                "ann item.made_ready repo#12",
                "ann item.merged repo#12@h1 approved"
            ]
        );
        assert_eq!(hub.writes(), ["READY repo#12", "READY repo#12", MERGED]);
    });
}

#[test]
fn without_approval_a_draft_is_made_ready_only_when_nothing_else_holds_the_merge() {
    each(|w| {
        w.require(false);
        let hub = Hub::with(&[("repo", 12)]);
        hub.set("repo", 12, |p| {
            p.draft = true;
            p.review = json!("REVIEW_REQUIRED");
        });
        w.in_review();
        w.gate(&hub);
        assert_eq!(hub.writes(), [""; 0]);
        hub.set("repo", 12, |p| p.review = Value::Null);
        let open = w.prs.open().unwrap();
        w.read_at(&open[0].id, "h1", "", PrState::Open, Ci::Passing);
        let entries = w.gate(&hub);
        assert_eq!(entries[0], "micold item.made_ready repo#12");
        assert_eq!(hub.writes(), ["READY repo#12", MERGED]);
    });
}

#[test]
fn a_merge_by_a_person_and_a_long_wait_are_told_once() {
    each(|w| {
        let (task, monitor) = w.in_review();
        w.change_at(w.now + 24 * 3600, |_| ());
        w.read_at(&monitor, "h1", "", PrState::Merged, Ci::Passing);
        w.advance();
        assert_eq!(w.phase(&task), "handoff");
        assert_eq!(w.events("merged_without_approval").len(), 1);
    });
    each(|w| {
        w.require(false);
        let (task, monitor) = w.in_review();
        w.read_at(&monitor, "h1", "", PrState::Merged, Ci::Passing);
        assert!(!w.queue.get(&task).unwrap().unwrap().merged_without_approval);
    });
    each(|mut w| {
        w.in_review();
        w.now += 24 * 3600;
        w.advance();
        w.now += 60;
        w.advance();
        assert_eq!(w.events("review_waiting").len(), 1);
    });
}

// What the first review of the gate found.

fn draft() -> PrDetails {
    PrDetails {
        draft: true,
        merge_state: "draft".to_owned(),
        ..PrDetails::default()
    }
}

#[test]
fn nothing_merges_while_github_has_not_said_whether_a_rule_holds() {
    // The last one is what was true before the draft became ready.
    for state in ["UNKNOWN", "", "SOMETHING_NEW", "DRAFT"] {
        each(|w| {
            let hub = Hub::with(&[("repo", 12)]);
            let (task, monitor) = w.in_review();
            w.asks(&task, DecisionKind::Approve, "h1").unwrap();
            hub.set("repo", 12, |p| p.merge_state = state);
            w.gate(&hub);
            w.gate(&hub);
            assert_eq!(hub.merges(), 0, "{state:?}");
            assert!(w.decisions(&task)[0].decision.open, "the approval stays");
            hub.set("repo", 12, |p| p.merge_state = "CLEAN");
            w.read_at(&monitor, "h1", "", PrState::Open, Ci::Passing);
            w.gate(&hub);
            assert_eq!(hub.merges(), 1);
        });
    }
}

#[test]
fn a_claim_is_settled_by_a_read_though_its_unit_was_closed_meanwhile() {
    each(|w| {
        let hub = Hub::with(&[("repo", 12)]);
        let (task, _) = w.in_review();
        let unit = w.queue.get(&task).unwrap().unwrap().unit.unwrap();
        w.asks(&task, DecisionKind::Approve, "h1").unwrap();
        // The merge got through, its answer was lost.
        let claim = Some((w.now, "repo#12".to_owned()));
        w.change(|b| b.edit_decision(&task, |d| d.merging = claim));
        hub.set("repo", 12, |p| p.state = "MERGED");
        let id = micold_core::coordination::unit::UnitId::new(&unit);
        w.units.set_state(&id, UnitState::Done).unwrap();
        assert!(end_done(&w.pr_env()).unwrap(), "nobody polls it any more");
        hub.unreadable.store(true, Ordering::SeqCst);
        w.gate_after(&hub, 60);
        assert!(w.decisions(&task)[0].merging.is_some(), "not read: held");
        hub.unreadable.store(false, Ordering::SeqCst);
        assert_eq!(
            w.gate_after(&hub, 120),
            ["ann item.merged repo#12@h1 approved"]
        );
        assert_eq!(w.phase(&task), "done");
        assert_eq!(hub.merges(), 0);
    });
}

#[test]
fn a_claim_ends_though_a_newer_pull_request_of_its_repository_was_reported() {
    each(|w| {
        let hub = Hub::with(&[("repo", 12), ("repo", 13)]);
        let (task, _) = w.in_review();
        w.asks(&task, DecisionKind::Approve, "h1").unwrap();
        w.gate_at(&hub, &AtomicI64::new(w.now), &|method, _| {
            if method == "PUT" {
                w.report(&task, 13);
            }
        });
        let held = &w.decisions(&task)[0];
        assert_eq!(held.merging, None);
        assert_eq!(held.decision.heads[0].result, Some(PrResult::Merged));
        assert_eq!(hub.merges(), 1);
    });
}

#[test]
fn a_later_approval_makes_the_draft_ready_that_the_first_one_could_not() {
    each(|w| {
        let hub = Hub::with(&[("repo", 12)]);
        hub.set("repo", 12, |p| p.draft = true);
        hub.ready_fails.store(true, Ordering::SeqCst);
        let (task, monitor) = w.in_review();
        w.read_with(&monitor, "h1", draft());
        w.asks(&task, DecisionKind::Approve, "h1").unwrap();
        w.gate(&hub);
        hub.set("repo", 12, |p| p.head = "h2");
        w.read_with(&monitor, "h2", draft());
        w.advance();
        assert_eq!(w.phase(&task), "review_ship");
        assert!(w.decisions(&task)[0].void.is_some());
        hub.ready_fails.store(false, Ordering::SeqCst);
        w.asks(&task, DecisionKind::Approve, "h2").unwrap();
        assert_eq!(
            w.gate(&hub),
            [
                "ann item.made_ready repo#12",
                "ann item.merged repo#12@h2 approved"
            ]
        );
    });
}

#[test]
fn without_approval_a_draft_that_github_calls_blocked_is_made_ready_and_merged() {
    each(|w| {
        w.require(false);
        let hub = Hub::with(&[("repo", 12)]);
        hub.set("repo", 12, |p| {
            (p.draft, p.merge_state) = (true, "BLOCKED");
        });
        let (task, _) = w.in_review();
        w.gate(&hub);
        assert_eq!(hub.writes(), ["READY repo#12", MERGED]);
        assert_eq!(w.phase(&task), "handoff");
    });
}

/// The seconds after the first one at which a failing request goes out, of the first 200.
const TRIES: [i64; 5] = [0, 10, 30, 70, 150];

/// Runs the gate every other second for 200 s; when a request that starts with `what` went out.
fn tries(w: &World, hub: &Arc<Hub>, what: &str) -> Vec<i64> {
    let count = || {
        let sent = hub.sent.lock().unwrap();
        sent.iter().filter(|s| s.starts_with(what)).count()
    };
    let mut at = Vec::new();
    for second in (0..200).step_by(2) {
        let before = count();
        w.gate_after(hub, second);
        at.extend(std::iter::repeat_n(second, count() - before));
    }
    at
}

#[test]
fn a_merge_that_could_not_be_sent_waits_longer_each_time_and_says_why() {
    each(|w| {
        let hub = Hub::with(&[("repo", 12)]);
        let (task, _) = w.in_review();
        w.asks(&task, DecisionKind::Approve, "h1").unwrap();
        // As for a repository that was renamed.
        *hub.fails.lock().unwrap() = Some(("GET", 301));
        assert_eq!(tries(&w, &hub, "GET"), TRIES);
        let held = &w.decisions(&task)[0];
        assert!(held.merging.is_none() && held.decision.open);
        assert_eq!(held.error.as_deref(), Some("unavailable"));
        // A user does not wait for the next try.
        *hub.fails.lock().unwrap() = None;
        retry(&w.env(), &task).unwrap();
        w.gate_after(&hub, 200);
        assert_eq!(w.phase(&task), "handoff");
        assert_eq!(w.decisions(&task)[0].error, None);
    });
    each(|w| {
        let hub = Hub::with(&[("repo", 12)]);
        let (task, _) = w.in_review();
        w.asks(&task, DecisionKind::Approve, "h1").unwrap();
        *hub.fails.lock().unwrap() = Some(("PUT", 502));
        assert_eq!(tries(&w, &hub, "PUT"), TRIES);
        assert!(w.decisions(&task)[0].error.is_some());
    });
}

#[test]
fn a_draft_that_cannot_be_made_ready_is_tried_ever_less_often() {
    for required in [true, false] {
        each(|w| {
            w.require(required);
            let hub = Hub::with(&[("repo", 12)]);
            hub.set("repo", 12, |p| p.draft = true);
            hub.ready_fails.store(true, Ordering::SeqCst);
            let (task, monitor) = w.in_review();
            w.read_with(&monitor, "h1", draft());
            if required {
                w.asks(&task, DecisionKind::Approve, "h1").unwrap();
            }
            assert_eq!(tries(&w, &hub, "READY"), TRIES, "required={required}");
            let ready = w.decisions(&task)[0].decision.heads[0].ready.clone();
            assert_eq!(ready, Some(Ready::Failed("not allowed".to_owned())));
        });
    }
}

#[test]
fn a_held_claim_is_read_ever_less_often_while_github_cannot_be_read() {
    each(|w| {
        let hub = Hub::with(&[("repo", 12)]);
        let (task, _) = w.in_review();
        w.asks(&task, DecisionKind::Approve, "h1").unwrap();
        let claim = Some((w.now - 60, "repo#12".to_owned()));
        w.change(|b| b.edit_decision(&task, |d| d.merging = claim));
        hub.unreadable.store(true, Ordering::SeqCst);
        assert_eq!(tries(&w, &hub, "READ"), TRIES);
        assert!(w.decisions(&task)[0].merging.is_some());
    });
}

#[test]
fn a_close_that_the_token_may_not_do_is_tried_again() {
    for status in [401, 403, 404] {
        each(|w| {
            let hub = Hub::with(&[("repo", 12)]);
            let (task, _) = w.in_review();
            w.asks(&task, DecisionKind::RejectClose, "h1").unwrap();
            *hub.fails.lock().unwrap() = Some(("PATCH", status));
            assert_eq!(tries(&w, &hub, "PATCH"), TRIES);
            let entry = &w.decisions(&task)[0].decision.heads[0];
            assert_eq!(entry.result, None);
            assert_eq!(entry.reason.as_deref(), Some("Not Found"));
            *hub.fails.lock().unwrap() = None;
            assert_eq!(w.gate_after(&hub, 400), ["ann item.pr_closed repo#12"]);
            let entry = &w.decisions(&task)[0].decision.heads[0];
            assert_eq!(entry.result, Some(PrResult::Closed));
            assert_eq!(entry.reason, None);
        });
    }
}

#[test]
fn a_worker_whose_branch_is_behind_reads_which_one_and_what_to_do() {
    each(|w| {
        let (task, monitor) = w.in_review();
        w.asks(&task, DecisionKind::Approve, "h1").unwrap();
        let behind = PrDetails {
            merge_state: "behind".to_owned(),
            ..PrDetails::default()
        };
        w.read_with(&monitor, "h1", behind);
        assert_eq!(w.phase(&task), "implement");
        let told = &w.returns()[0];
        assert_eq!(told["cause"], "behind");
        assert_eq!(told["prs"][0]["pr"], "repo#12");
        assert_eq!(told["prs"][0]["behind"], true);
        assert!(told["next"].as_str().unwrap().contains("up to date"));
    });
}

#[test]
fn an_item_whose_pull_request_was_closed_can_be_sent_back_and_rejected() {
    for (kind, phase) in [
        (DecisionKind::Changes, "implement"),
        (DecisionKind::RejectTodo, "todo"),
        (DecisionKind::RejectClose, "rejected"),
    ] {
        each(|w| {
            let (task, monitor) = w.in_review();
            w.read_at(&monitor, "h1", "", PrState::Closed, Ci::Passing);
            let none = |kind| NewDecision {
                heads: vec![],
                ..by(kind, "ann", "h1")
            };
            let approved = w.decide(&task, none(DecisionKind::Approve));
            assert_eq!(approved, Err(DecideRefusal::HeadsChanged));
            // One that the user saw open is another state than this one.
            let seen = w.decide(&task, by(kind, "ann", "h1"));
            assert_eq!(seen, Err(DecideRefusal::HeadsChanged));
            w.decide(&task, none(kind)).unwrap();
            assert_eq!(w.phase(&task), phase);
        });
    }
}

#[test]
fn a_long_note_leaves_the_event_readable() {
    each(|w| {
        let (task, _) = w.in_review();
        let long = Asked {
            kind: DecisionKind::Changes,
            by: ("ann".to_owned(), "Ann".to_owned()),
            note: Some("\"é".repeat(MAX_NOTE_BYTES / 3)),
            heads: vec![("repo".to_owned(), 12, "h1".to_owned())],
        };
        merge_gate::decide(&w.env(), &|_, _, _, _| (), &task, long).unwrap();
        let told = w.returns();
        assert!(told[0]["note"].as_str().unwrap().starts_with("\"é"));
        assert_eq!(told[0]["bounces"], 0, "nothing after the note is lost");
    });
}

#[test]
fn a_note_is_not_told_again_with_a_later_review() {
    each(|mut w| {
        let (task, monitor) = w.in_review();
        w.asks(&task, DecisionKind::Changes, "h1").unwrap();
        assert_eq!(w.returns()[0]["note"], "do it over");
        w.now += 60;
        w.report(&task, 12);
        w.read_at(&monitor, "h2", "", PrState::Open, Ci::Passing);
        w.advance();
        assert_eq!(w.phase(&task), "review_ship");
        let review = PrDetails {
            merge_state: "clean".to_owned(),
            changes_review: Some(ReviewLink {
                id: "r1".to_owned(),
                url: None,
            }),
            ..PrDetails::default()
        };
        w.read_with(&monitor, "h2", review);
        assert_eq!(w.phase(&task), "implement");
        let told = w.returns();
        let told = told.last().unwrap();
        assert_eq!(told["cause"], "changes_requested");
        assert_eq!(told["note"], Value::Null, "that was about another commit");
    });
}

#[test]
fn a_merge_forgets_the_refusal_before_it() {
    each(|w| {
        let hub = Hub::with(&[("repo", 12)]);
        let (task, _) = w.in_review();
        w.asks(&task, DecisionKind::Approve, "h1").unwrap();
        *hub.fails.lock().unwrap() = Some(("PUT", 403));
        w.gate(&hub);
        assert!(w.decisions(&task)[0].decision.heads[0].reason.is_some());
        *hub.fails.lock().unwrap() = None;
        // Somebody merged it on GitHub at the approved commit while the claim of a new try is held.
        let claim = Some((w.now, "repo#12".to_owned()));
        w.change(|b| b.edit_decision(&task, |d| d.merging = claim));
        hub.set("repo", 12, |p| p.state = "MERGED");
        w.gate_after(&hub, 60);
        assert_eq!(w.phase(&task), "handoff");
        assert_eq!(w.decisions(&task)[0].decision.heads[0].reason, None);
    });
}

#[test]
fn an_accepted_merge_forgets_the_failures_before_it() {
    each(|w| {
        let hub = Hub::with(&[("repo", 12)]);
        let (task, _) = w.in_review();
        w.asks(&task, DecisionKind::Approve, "h1").unwrap();
        let count = || {
            w.decisions(&task)[0].decision.heads[0]
                .tries
                .map(|t| t.count)
        };
        *hub.fails.lock().unwrap() = Some(("GET", 301));
        for second in [0, 10, 30] {
            w.gate_after(&hub, second);
        }
        assert_eq!(count(), Some(3));
        *hub.fails.lock().unwrap() = None;
        w.gate_at(&hub, &AtomicI64::new(w.now + 70), &|method, _| {
            if method == "PUT" {
                hub.unreadable.store(true, Ordering::SeqCst);
            }
        });
        assert_eq!(hub.merges(), 1);
        assert_eq!(count(), Some(1), "only the read after it failed");
    });
}

/// FR-047: GitHub refuses the approved head, as a person pushed and merged another commit meanwhile.
#[test]
fn a_merge_of_another_commit_under_the_claim_is_not_the_approved_one() {
    each(|w| {
        let hub = Hub::with(&[("repo", 12)]);
        let (task, _) = w.in_review();
        w.asks(&task, DecisionKind::Approve, "h1").unwrap();
        *hub.merge.lock().unwrap() =
            Some(Ok((409, json!({"message": "Head branch was modified"}))));
        let audit = w.gate_at(&hub, &AtomicI64::new(w.now), &|method, _| {
            if method == "PUT" {
                hub.set("repo", 12, |p| (p.head, p.state) = ("h2", "MERGED"));
            }
        });
        assert_eq!(audit, [""; 0], "nobody approved h2");
        let decided = &w.decisions(&task)[0];
        assert_eq!(decided.decision.heads[0].result, None);
        assert_eq!(decided.merging, None);
        assert_eq!(w.phase(&task), "handoff");
        let t = w.queue.get(&task).unwrap().unwrap();
        assert!(t.merged_without_approval);
        assert_eq!(w.events("merged_without_approval").len(), 1);
    });
}

/// #2900 FR-003: a pull request that a lookup found moves, marks and merges nothing, before a report
/// and after one, also in a project without approval; its report is what counts.
#[test]
fn a_pull_request_that_is_only_monitored_moves_and_merges_nothing() {
    each(|w| {
        w.require(false);
        let task = w.add("a", "one", None);
        let unit = w.planned(&task);
        let hub = Hub::with(&[("repo", 12), ("repo", 13)]);
        let stands = |number: u64, why: &str| {
            let before = w.queue.get(&task).unwrap().unwrap();
            let found = w.prs.monitor_only("c1", "a", "repo", number, &unit, w.now);
            let Registered::Monitor(m) = found.unwrap() else {
                panic!("watched elsewhere");
            };
            for (head, ci) in [("h1", Ci::Failing), ("h2", Ci::Passing)] {
                w.read_at(&m.id, head, "", PrState::Open, ci);
                assert_eq!(w.gate(&hub), [""; 0], "{why}");
                let after = w.queue.get(&task).unwrap().unwrap();
                assert_eq!(after.phase_text(), before.phase_text(), "{why}");
                assert_eq!(after.blocks(), before.blocks(), "{why}");
                assert_eq!(after.reported_at, before.reported_at, "{why}");
            }
            assert_eq!(hub.writes(), [""; 0], "{why}");
        };
        assert_eq!(w.phase(&task), "implement");
        stands(12, "never reported");
        let reported = w.report(&task, 11);
        w.read_at(&reported, "h1", "", PrState::Closed, Ci::Passing);
        assert_ne!(w.phase(&task), "review_ship");
        stands(13, "one was reported before");
        let m = w.report(&task, 13);
        w.read_at(&m, "h3", "", PrState::Open, Ci::Passing);
        assert_eq!(w.phase(&task), "review_ship", "its report counts");
    });
}

/// #3178: changes may be asked for while the checks run, and then only changes.
#[test]
fn changes_asked_for_in_ci_send_the_item_back_to_implement() {
    each(|w| {
        let task = w.add("a", "one", None);
        w.planned(&task);
        let monitor = w.report(&task, 12);
        w.read_at(&monitor, "h1", "", PrState::Open, Ci::Pending);
        assert_eq!(w.phase(&task), "ci");
        assert_eq!(
            w.decide(&task, by(DecisionKind::Approve, "ann", "h1")),
            Err(DecideRefusal::NotInReview)
        );
        w.decide(&task, by(DecisionKind::Changes, "ann", "h1"))
            .unwrap();
        assert_eq!(w.phase(&task), "implement");
        assert!(w.decisions(&task)[0].finished_at.is_some());
    });
}

/// #3158: the owner takes the approval back while the merge waits; nothing is sent.
#[test]
fn a_withdrawn_approval_sends_no_merge_and_the_item_waits_for_approval_again() {
    each(|w| {
        let hub = Hub::with(&[("repo", 12)]);
        let (task, _) = w.in_review();
        assert_eq!(w.withdraws(&task), Err("not_approved".to_owned()));
        assert_eq!(w.withdraws("none"), Err("not_found".to_owned()));
        w.asks(&task, DecisionKind::Approve, "h1").unwrap();
        let entry = w.withdraws(&task).unwrap();
        assert_eq!(entry, "ann item.approval_withdrawn repo#12@h1");
        assert_eq!(w.gate(&hub), [""; 0]);
        assert_eq!(hub.writes(), [""; 0]);
        assert_eq!(w.phase(&task), "review_ship");
        let held = &w.decisions(&task)[0];
        assert!(!held.decision.open);
        assert_eq!(held.void.map(|(_, c)| c), Some(MoveCause::Withdrawn));
        assert_eq!(w.events("item_decided").len(), 1);
        assert_eq!(w.withdraws(&task), Err("not_approved".to_owned()));
        // It can be approved again.
        w.asks(&task, DecisionKind::Approve, "h1").unwrap();
        w.gate(&hub);
        assert_eq!(hub.writes(), [MERGED]);
    });
}

#[test]
fn a_refused_merge_can_still_be_withdrawn() {
    each(|w| {
        let hub = Hub::with(&[("repo", 12)]);
        let (task, _) = w.in_review();
        w.asks(&task, DecisionKind::Approve, "h1").unwrap();
        let refusal = json!({"message": "Resource not accessible"});
        *hub.merge.lock().unwrap() = Some(Ok((403, refusal)));
        w.gate(&hub);
        w.withdraws(&task).unwrap();
        w.gate_after(&hub, 3600);
        assert_eq!(hub.merges(), 1);
    });
}

#[test]
fn a_withdrawal_is_refused_once_the_merge_is_claimed_or_done() {
    each(|w| {
        let hub = Hub::with(&[("repo", 12)]);
        let (task, _) = w.in_review();
        w.asks(&task, DecisionKind::Approve, "h1").unwrap();
        let under_way = Mutex::new(None);
        w.gate_at(&hub, &AtomicI64::new(w.now), &|method, _| {
            if method == "PUT" {
                *under_way.lock().unwrap() = Some(w.withdraws(&task));
            }
        });
        let refused = under_way.into_inner().unwrap();
        assert_eq!(refused, Some(Err("merge_under_way".to_owned())));
        assert_eq!(w.phase(&task), "handoff");
        assert_eq!(w.withdraws(&task), Err("already_merged".to_owned()));
        assert!(w.decisions(&task)[0].void.is_none());
    });
}

#[test]
fn a_withdrawal_is_refused_when_a_pull_request_was_merged_or_none_is_needed() {
    // Somebody merged it on GitHub.
    each(|w| {
        let (task, monitor) = w.in_review();
        w.asks(&task, DecisionKind::Approve, "h1").unwrap();
        w.read_at(&monitor, "h1", "", PrState::Merged, Ci::Passing);
        assert_eq!(w.withdraws(&task), Err("already_merged".to_owned()));
    });
    // The project merges without an approval: the withdrawal would stop nothing.
    each(|w| {
        let (task, _) = w.in_review();
        w.asks(&task, DecisionKind::Approve, "h1").unwrap();
        w.require(false);
        let refused = Err("merges_without_approval".to_owned());
        assert_eq!(w.withdraws(&task), refused);
        assert!(w.decisions(&task)[0].decision.open);
    });
}
