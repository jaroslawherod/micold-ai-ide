//! A worker's turn ended without a report (#2900): the open pull requests of its task's branch are
//! monitored, and the worker of a ready one is told once to report it. Nothing here reports, moves a
//! task, makes a pull request ready or merges it.

use std::time::Duration;

use micold_core::access::scoped_credential::SecretToken;
use micold_core::coordination::unit::{StoredUnit, UnitState};
use micold_core::review::pull_request::{
    list_args, newest_open, read_list_outcome, BranchPrState, ReadingFailure,
};
use micold_core::trackers::github::GhRunner;
use serde_json::json;

use crate::coordination::board::refusal_words;
use crate::coordination::messages::{asks, pointer_again, store_worker_event, MessageEnv, Pointer};
use crate::coordination::pr_monitors_store::Registered;
use crate::coordination::pr_watch::{unit_labels, PrEnv, Source};
use crate::coordination::queue::{loaded, QueueEnv};
use crate::coordination::unit_supervision::is_event;

/// The event type a worker reads.
pub const UNREPORTED_EVENT: &str = "unreported_pr";

/// What the worker does about one that it did not report.
const NEXT: &str = "call report_pr with this repository and number when your work is finished; until then the \
                    task stays in IMPLEMENT and nothing is merged. Go on when it is not finished: this is said once";

/// How long one repository is waited for.
const READ_LIMIT: Duration = Duration::from_secs(20);

/// What a lookup needs beside the stores.
pub struct Lookup<'a> {
    /// The repository and token of a repository label of the unit's project.
    pub source_of: &'a dyn Fn(&str) -> Source,
    /// The runner of a token.
    pub runner_of: &'a (dyn Fn(SecretToken) -> Box<dyn GhRunner> + Sync),
    /// Whether the unit still stands at the turn end the lookup was started for. Asked once.
    pub fit: &'a dyn Fn() -> bool,
    /// The time now, Unix seconds.
    pub now: &'a dyn Fn() -> i64,
}

/// What a lookup did.
#[derive(Debug, Default)]
pub struct Looked {
    /// Whether a pull request was linked, so that the poller and the views are told.
    pub monitored: bool,
    /// The pointers to type.
    pub pointers: Vec<Pointer>,
}

struct Found {
    repository: String,
    number: u64,
    ready: bool,
}

/// Look up `unit`'s unreported pull requests. `prs.now` is when the lookup began. A repository that
/// cannot be read is logged and left out.
pub fn run(
    prs: &PrEnv<'_>,
    env: &QueueEnv<'_>,
    unit: &StoredUnit,
    lookup: &Lookup<'_>,
) -> Result<Looked, micold_core::platform::protocol::messages::CoordinatorCallError> {
    let id = unit.record.id.as_str();
    let found = list(unit, lookup);
    let mut looked = Looked::default();
    if found.is_empty() || !still_waits(prs, env, unit, lookup)? {
        return Ok(looked);
    }
    let coordinator = unit.record.coordinator.as_str();
    let board = loaded(env)?;
    let mut open = board.tasks.iter().filter(|t| t.is_open());
    let task = open.find(|t| t.unit.as_deref() == Some(id));
    let task = task.map(|t| t.task.id.clone());
    let menv = MessageEnv {
        messages: prs.messages,
        units: prs.units,
        now: (lookup.now)(),
    };
    for pr in found {
        let registered = prs.prs.monitor_only(
            coordinator,
            &unit.record.project,
            &pr.repository,
            pr.number,
            id,
            menv.now,
        );
        let monitor = match registered {
            Ok(Registered::Monitor(monitor)) => monitor,
            // Another coordinator's: it is left alone.
            Ok(Registered::Elsewhere) => continue,
            Err(error) => {
                tracing::warn!(unit = id, %error, "unreported pull request: not stored");
                continue;
            }
        };
        looked.monitored = true;
        // A report cleared the mark of this pull request's link: there is nothing to remind of.
        let marked = (monitor.id.as_str(), id, true);
        if !pr.ready
            || !prs.prs.links().is_ok_and(|links| {
                links
                    .iter()
                    .any(|l| (l.monitor.as_str(), l.unit.as_str(), l.only_monitored) == marked)
            })
        {
            continue;
        }
        // One event for each pull request, for good.
        let key = format!("{id}:unreported:{}#{}", pr.repository, pr.number);
        let all = match menv.messages.list(coordinator) {
            Ok(all) => all,
            Err(error) => {
                tracing::warn!(unit = id, %error, "unreported pull request: messages not read");
                continue;
            }
        };
        if let Some(earlier) = all.iter().find(|(m, _)| is_event(&m.message, &key)) {
            looked.pointers.extend(pointer_again(&menv, earlier)?);
            continue;
        }
        let refusals = task.as_ref().map(|task| board.refusals(task));
        let mut refusals = refusals.into_iter().flatten();
        let refused = refusals
            .find(|((repository, number), _)| (repository, number) == (&pr.repository, &pr.number));
        let next = refused.map(|(pr, refusal)| {
            format!(
                "{}. Run these steps with the flow program, push the commit they passed for, and call \
                 report_pr again; until then the task stays in IMPLEMENT and nothing is merged. This is \
                 said once",
                refusal_words(pr, refusal)
            )
        });
        let next = next.unwrap_or_else(|| NEXT.to_owned());
        let body = json!({
            "task": task,
            "repository": pr.repository,
            "number": pr.number,
            "next": next,
        });
        // Said to the worker: without a session there is nobody to say it to.
        let Some(session) = unit.session_id.as_deref() else {
            continue;
        };
        let (_, pointer) = store_worker_event(
            &menv,
            coordinator,
            session,
            Some(id),
            &key,
            UNREPORTED_EVENT,
            "your pull request is not reported",
            &body.to_string(),
        )?;
        looked.pointers.extend(pointer);
    }
    Ok(looked)
}

/// The newest open pull request of the unit's branch in each of its repositories, all asked at once.
fn list(unit: &StoredUnit, lookup: &Lookup<'_>) -> Vec<Found> {
    let id = unit.record.id.as_str();
    let branches = [unit.record.worktree.clone()];
    let sources: Vec<(String, Source)> = unit_labels(unit)
        .into_iter()
        .map(|label| {
            let source = (lookup.source_of)(&label);
            (label, source)
        })
        .collect();
    let (runner_of, branches) = (lookup.runner_of, &branches);
    let now = u64::try_from((lookup.now)()).unwrap_or(0);
    std::thread::scope(|scope| {
        let asked: Vec<_> = sources
            .into_iter()
            .map(|(label, source)| {
                scope.spawn(move || {
                    let (Some(repo), Some(token)) = (source.repo, source.token) else {
                        tracing::warn!(
                            unit = id,
                            repository = label,
                            failure = ?ReadingFailure::Unavailable,
                            "unreported pull request: no repository or token"
                        );
                        return None;
                    };
                    let args = list_args(&repo, branches);
                    let outcome = runner_of(token).run(args, READ_LIMIT);
                    match read_list_outcome(&outcome, branches, now) {
                        Ok(list) => newest_open(&list, &branches[0]).map(|pr| Found {
                            repository: label,
                            number: pr.number,
                            ready: pr.state == BranchPrState::Open,
                        }),
                        Err(failure) => {
                            tracing::warn!(
                                unit = id,
                                repository = label,
                                ?failure,
                                "unreported pull request: not read"
                            );
                            None
                        }
                    }
                })
            })
            .collect();
        asked
            .into_iter()
            .filter_map(|read| read.join().ok().flatten())
            .collect()
    })
}

/// Whether what was found still counts: the unit runs, its task awaits a report, it asks nothing,
/// nothing was sent to it since the lookup began, and it stands at the same turn end.
fn still_waits(
    prs: &PrEnv<'_>,
    env: &QueueEnv<'_>,
    unit: &StoredUnit,
    lookup: &Lookup<'_>,
) -> Result<bool, micold_core::platform::protocol::messages::CoordinatorCallError> {
    let id = unit.record.id.as_str();
    let (Ok(units), Ok(all)) = (
        prs.units.units(),
        prs.messages.list(unit.record.coordinator.as_str()),
    ) else {
        return Ok(false);
    };
    let runs = units.iter().any(|u| {
        u.record.id.as_str() == id && u.record.state == UnitState::Running && !u.is_parked()
    });
    let session = unit.session_id.as_deref();
    let sent = all
        .iter()
        .any(|(m, _)| m.message.to_session.as_deref() == session && m.created_at > prs.now);
    if !runs || sent || asks(&all, id) {
        return Ok(false);
    }
    let board = loaded(env)?;
    let awaits = board
        .tasks
        .iter()
        .find(|t| t.is_open() && t.unit.as_deref() == Some(id))
        .is_some_and(|t| board.awaits_report(&t.task.id));
    // Last, so that the time limit is judged just before the write.
    Ok(awaits && (lookup.fit)())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::coordination::board::{change, Projects};
    use crate::coordination::operations::ask_coordinator::{self, Question};
    use crate::coordination::operations::fixtures::{askers, repos, Board};
    use crate::coordination::operations::judge_report::NoFacts;
    use crate::coordination::operations::{hold_task, record_plan, report_pr};
    use crate::coordination::task_steps_store::StandingRefusal;
    use micold_core::coordination::message::MessageStore as _;
    use micold_core::coordination::task_steps::{MissingStep, StepKnown};
    use micold_core::fleet::store::UnitStore as _;
    use micold_core::platform::process::RunOutcome;
    use micold_core::trackers::github::GithubRepo;

    /// Answers every list with one pull request of branch `one`, or with a failure.
    #[derive(Debug, Clone, Copy)]
    struct Gh(Option<bool>);

    impl GhRunner for Gh {
        fn run(&self, _: Vec<String>, _: Duration) -> RunOutcome {
            let Some(draft) = self.0 else {
                return RunOutcome::TimedOut {
                    stderr: String::new(),
                };
            };
            let node = json!({
                "number": 5, "title": "t", "url": "u", "state": "OPEN", "isDraft": draft,
                "createdAt": "2026-01-01T00:00:00Z", "isCrossRepository": false,
                "baseRefName": "main", "headRefName": "one", "headRefOid": "0a",
                "commits": { "nodes": [] },
            });
            let body = json!({ "data": { "repository": {
                "defaultBranchRef": { "name": "main" }, "p0": { "nodes": [node] },
            }}});
            RunOutcome::Exited {
                code: 0,
                stdout: format!("HTTP/2.0 200 OK\r\n\r\n{body}").into_bytes(),
                stderr: String::new(),
            }
        }
    }

    fn look(board: &Board, unit: &str, gh: Gh, fit: bool) -> Looked {
        look_while(board, unit, gh, fit, 0, &|| {})
    }

    /// [`look`], with `during` done while GitHub answers.
    fn look_while(
        board: &Board,
        unit: &str,
        gh: Gh,
        fit: bool,
        began_ago: i64,
        during: &(dyn Fn() + Sync),
    ) -> Looked {
        let coordination = &board.coordination;
        let now = coordination.now();
        let prs = PrEnv {
            prs: &coordination.prs,
            messages: &*coordination.messages,
            units: &*coordination.units,
            now: now - began_ago,
            facts: &NoFacts,
        };
        let units = coordination.units.units().unwrap();
        let unit = units.iter().find(|u| u.record.id.as_str() == unit).unwrap();
        let lookup = Lookup {
            source_of: &|_| Source {
                repo: GithubRepo::from_remote_url("https://github.com/octo/repo"),
                token: Some(SecretToken::new("token")),
            },
            runner_of: &move |_| {
                during();
                Box::new(gh)
            },
            fit: &|| fit,
            now: &|| now,
        };
        run(&prs, &coordination.queue_env(), unit, &lookup).unwrap()
    }

    /// The worker `one`, past PLAN.
    fn implementing(board: &Board) -> String {
        let (_, id) = board.worker("one", "s1");
        let env = board.coordination.queue_env();
        record_plan::run(&env, &id, "plan").unwrap();
        id
    }

    fn events(board: &Board) -> usize {
        let all = board.coordination.messages.list("c1").unwrap();
        all.iter()
            .filter(|(m, _)| m.message.request_id.contains(":unreported:"))
            .count()
    }

    #[test]
    fn a_ready_pull_request_is_monitored_and_its_worker_told_once() {
        let board = Board::new();
        let id = implementing(&board);
        let first = look(&board, &id, Gh(Some(false)), true);
        assert!(first.monitored);
        let links = board.coordination.prs.links().unwrap();
        assert!(links[0].only_monitored);
        look(&board, &id, Gh(Some(false)), true);
        assert_eq!(events(&board), 1);
        let env = board.coordination.queue_env();
        let board_now = loaded(&env).unwrap();
        assert!(board_now.awaits_report(&board_now.tasks[0].task.id));
    }

    /// #3061 FR-013: the pull request of a refused report is looked for also beside an accepted one that is open.
    #[test]
    fn a_refused_one_is_told_once_with_its_missing_steps() {
        let board = Board::new();
        let id = implementing(&board);
        let coordination = &board.coordination;
        let env = coordination.queue_env();
        let prs = coordination.pr_env(coordination.now());
        let units = coordination.units.units().unwrap();
        let task = loaded(&env).unwrap().tasks[0].task.id.clone();
        let refusal = StandingRefusal {
            commit: "1a2b3c4d5e6f".to_owned(),
            missing: vec![MissingStep {
                action: "review".to_owned(),
                id: "review/1".to_owned(),
                name: "review".to_owned(),
                known: StepKnown::NeverRan,
            }],
            at: 0,
        };
        change(&env, &Projects::default(), None, |board| {
            board.refuse(&task, &("p".to_owned(), 5), refusal)
        })
        .unwrap();
        report_pr::run(&prs, &env, &units[0], &repos, None, 4, None).unwrap();
        for _ in 0..2 {
            assert!(look(&board, &id, Gh(Some(false)), true).monitored);
        }
        assert_eq!(events(&board), 1);
        let all = coordination.messages.list("c1").unwrap();
        let mut told = all
            .iter()
            .filter(|(m, _)| m.message.request_id.contains(":unreported:"));
        let body = &told.next().unwrap().0.message.body;
        for part in ["p#5", "review/1 (review): never ran", "report_pr again"] {
            assert!(body.contains(part), "{part}: {body}");
        }
    }

    #[test]
    fn a_draft_is_monitored_without_a_word_to_the_worker() {
        let board = Board::new();
        let id = implementing(&board);
        let looked = look(&board, &id, Gh(Some(true)), true);
        assert!(looked.monitored && looked.pointers.is_empty());
        assert_eq!(events(&board), 0);
    }

    #[test]
    fn a_failed_read_or_a_turn_that_went_on_stores_nothing() {
        let board = Board::new();
        let id = implementing(&board);
        for looked in [
            look(&board, &id, Gh(None), true),
            look(&board, &id, Gh(Some(false)), false),
        ] {
            assert!(!looked.monitored);
        }
        assert!(board.coordination.prs.links().unwrap().is_empty());
        assert_eq!(events(&board), 0);
    }

    #[test]
    fn a_draft_made_ready_is_told_of_once() {
        let board = Board::new();
        let id = implementing(&board);
        look(&board, &id, Gh(Some(true)), true);
        assert_eq!(events(&board), 0);
        look(&board, &id, Gh(Some(false)), true);
        look(&board, &id, Gh(Some(false)), true);
        assert_eq!(events(&board), 1);
    }

    #[test]
    fn a_task_that_does_not_await_a_report_gets_nothing() {
        // Still in PLAN.
        let board = Board::new();
        let (_, id) = board.worker("one", "s1");
        assert!(!look(&board, &id, Gh(Some(false)), true).monitored);
        // Reported already.
        let board = Board::new();
        let id = implementing(&board);
        let coordination = &board.coordination;
        let prs = PrEnv {
            prs: &coordination.prs,
            messages: &*coordination.messages,
            units: &*coordination.units,
            now: coordination.now(),
            facts: &NoFacts,
        };
        let units = coordination.units.units().unwrap();
        let env = coordination.queue_env();
        report_pr::run(&prs, &env, &units[0], &repos, None, 4, None).unwrap();
        assert!(!look(&board, &id, Gh(Some(false)), true).monitored);
        assert_eq!(events(&board), 0);
    }

    #[test]
    fn a_pull_request_of_another_coordinator_is_left_alone() {
        let board = Board::new();
        let id = implementing(&board);
        let coordination = &board.coordination;
        let units = coordination.units.units().unwrap();
        let labels = unit_labels(&units[0]);
        coordination
            .prs
            .register("other", "p", &labels[0], 5, None, coordination.now())
            .unwrap();
        let looked = look(&board, &id, Gh(Some(false)), true);
        assert!(!looked.monitored && looked.pointers.is_empty());
        assert_eq!(events(&board), 0);
    }

    #[test]
    fn a_hold_a_report_or_a_question_that_arrives_during_the_lookup_drops_its_result() {
        for case in ["hold", "report", "question"] {
            let board = Board::new();
            let id = implementing(&board);
            let coordination = &board.coordination;
            let units = coordination.units.units().unwrap();
            let task = loaded(&coordination.queue_env()).unwrap().tasks[0]
                .task
                .id
                .clone();
            let during = || {
                let env = coordination.queue_env();
                match case {
                    "hold" => {
                        let [by, _] = askers();
                        hold_task::run(&env, &by, &task).unwrap();
                    }
                    "report" => {
                        let prs = PrEnv {
                            prs: &coordination.prs,
                            messages: &*coordination.messages,
                            units: &*coordination.units,
                            now: coordination.now(),
                            facts: &NoFacts,
                        };
                        report_pr::run(&prs, &env, &units[0], &repos, None, 5, None).unwrap();
                    }
                    _ => {
                        let question = Question {
                            request_id: "q".into(),
                            subject: "s",
                            body: "b",
                            options: Vec::new(),
                        };
                        ask_coordinator::run(&env, &units[0], "s1", question).unwrap();
                    }
                }
            };
            look_while(&board, &id, Gh(Some(false)), true, 0, &during);
            assert_eq!(events(&board), 0, "{case}");
            let links = coordination.prs.links().unwrap();
            assert!(links.iter().all(|l| !l.only_monitored), "{case}");
        }
    }

    #[test]
    fn each_worker_is_judged_by_its_own_task() {
        let board = Board::new();
        // The first task stays in PLAN; the second is the one looked up.
        board.worker("zero", "s0");
        let id = implementing(&board);
        assert!(look(&board, &id, Gh(Some(false)), true).monitored);
        let tasks = loaded(&board.coordination.queue_env()).unwrap().tasks;
        let own = tasks.iter().find(|t| t.unit.as_deref() == Some(&id));
        let all = board.coordination.messages.list("c1").unwrap();
        let told = all
            .iter()
            .find(|(m, _)| m.message.request_id.contains(":unreported:"))
            .unwrap();
        let body: serde_json::Value = serde_json::from_str(&told.0.message.body).unwrap();
        assert_eq!(body["task"], own.unwrap().task.id);
    }

    #[test]
    fn a_stopped_unit_or_a_message_sent_during_the_lookup_drops_its_result() {
        for case in ["stopped", "sent"] {
            let board = Board::new();
            let id = implementing(&board);
            let coordination = &board.coordination;
            let units = coordination.units.units().unwrap();
            let during = || match case {
                "stopped" => coordination
                    .units
                    .set_state(&units[0].record.id, UnitState::Failed)
                    .unwrap(),
                _ => {
                    let env = MessageEnv {
                        messages: &*coordination.messages,
                        units: &*coordination.units,
                        now: coordination.now(),
                    };
                    store_worker_event(&env, "c1", "s1", Some(&id), "k", "note", "s", "b").unwrap();
                }
            };
            let looked = look_while(&board, &id, Gh(Some(false)), true, 1, &during);
            assert!(!looked.monitored, "{case}");
        }
    }
}
