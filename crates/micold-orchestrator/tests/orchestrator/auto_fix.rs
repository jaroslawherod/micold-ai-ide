//! Failed checks and merge conflicts that reach the worker by themselves (#3072), on both dialects.

use micold_core::coordination::pr_monitor::{CheckLink, Ci, Mergeable, PrDetails};
use micold_core::fleet::store::UnitStore;
use micold_orchestrator::coordination::board::{reported, wall_ms};
use micold_orchestrator::coordination::board_store::Reads;
use micold_orchestrator::coordination::messages::MessageEnv;
use micold_orchestrator::coordination::operations::answer_question;
use micold_orchestrator::coordination::pr_monitors_store::Registered;
use micold_orchestrator::coordination::queue::boot;
use serde_json::{json, Value};

use super::board::{each, World};

const METHOD: &str = "merge origin/release/2 into your branch (no rebase, no force push), resolve \
                      the conflict, push, then call report_pr again";

/// A pull request into `release/2` that conflicts with it.
fn conflict() -> PrDetails {
    PrDetails {
        mergeable: Mergeable::Conflicting,
        base: Some("release/2".to_owned()),
        ..PrDetails::default()
    }
}

/// `details` with the failed check `build`.
fn failed(details: PrDetails) -> PrDetails {
    PrDetails {
        checks: vec![CheckLink {
            name: "build".to_owned(),
            url: None,
        }],
        checks_key: "t1".to_owned(),
        ..details
    }
}

fn next(body: &Value) -> &str {
    body["next"].as_str().unwrap()
}

impl World {
    fn look(&self, monitor: &str, details: PrDetails, head: &str, ci: Ci) {
        self.store_read(monitor, details, head, ci);
        self.advance();
    }

    /// What the worker of `task` was told of its return.
    fn told(&self, task: &str) -> Vec<Value> {
        self.bodies("returned", Some(&format!("s-{task}")))
    }

    /// A task at work whose pull request is watched and was not reported; its unit and monitor.
    fn at_work(&self, task: &str) -> (String, String) {
        let unit = self.planned(task);
        let made = self
            .prs
            .register("c1", "a", "repo", 12, Some(&unit), self.now)
            .unwrap();
        let Registered::Monitor(m) = made else {
            panic!("watched elsewhere");
        };
        (unit, m.id)
    }

    /// Runs the board and ends before anything is told.
    fn stops_before_it_tells(&self) {
        let units = self.units.units().unwrap();
        let reads = Reads {
            units: &units,
            selections: &Default::default(),
            registry: None,
            removed: None,
            lost: None,
            fresh: false,
            now: self.now,
        };
        self.queue.advance(reads).unwrap();
    }
}

#[test]
fn a_conflict_returns_the_task_once_and_names_the_method() {
    each(|w| {
        let task = w.add("a", "one", None);
        w.planned(&task);
        let monitor = w.report(&task, 12);
        w.look(&monitor, conflict(), "h1", Ci::Pending);
        assert_eq!(w.phase(&task), "implement");
        w.look(&monitor, conflict(), "h1", Ci::Pending);
        boot(&w.env()).unwrap();
        let told = w.told(&task);
        assert_eq!(told.len(), 1, "{told:?}");
        assert_eq!(told[0]["cause"], "conflict");
        let pr = &told[0]["prs"][0];
        assert_eq!(
            (&pr["base"], &pr["conflict"]),
            (&json!("release/2"), &json!(true))
        );
        assert_eq!(next(&told[0]), METHOD);
        // Its base is not known.
        let unnamed = PrDetails {
            base: None,
            ..conflict()
        };
        let other = w.add("b", "two", None);
        w.planned(&other);
        let monitor = w.report(&other, 13);
        w.look(&monitor, unnamed, "h1", Ci::Pending);
        let told = w.told(&other);
        assert!(
            next(&told[0]).starts_with("merge its base branch into your branch"),
            "{told:?}"
        );
    });
}

#[test]
fn failed_checks_and_a_conflict_are_one_message_with_both_steps() {
    each(|w| {
        let task = w.add("a", "one", None);
        w.planned(&task);
        let monitor = w.report(&task, 12);
        w.look(&monitor, failed(conflict()), "h1", Ci::Failing);
        let told = w.told(&task);
        assert_eq!(told.len(), 1, "{told:?}");
        assert_eq!(told[0]["cause"], "checks_failed");
        let pr = &told[0]["prs"][0];
        assert_eq!(
            (&pr["checks"][0]["name"], &pr["conflict"]),
            (&json!("build"), &json!(true))
        );
        assert!(next(&told[0]).contains("fix what failed"), "{told:?}");
        assert!(next(&told[0]).contains(METHOD), "{told:?}");
    });
}

#[test]
fn a_conflict_at_work_is_told_once_and_the_task_stays() {
    each(|w| {
        let task = w.add("a", "one", None);
        let (_, monitor) = w.at_work(&task);
        w.look(&monitor, conflict(), "h1", Ci::Pending);
        w.look(&monitor, conflict(), "h1", Ci::Pending);
        boot(&w.env()).unwrap();
        assert_eq!(w.phase(&task), "implement");
        let told = w.told(&task);
        assert_eq!(told.len(), 1, "{told:?}");
        assert_eq!(told[0]["cause"], "conflict");
        assert_eq!(told[0]["prs"][0]["head"], "h1");
        assert_eq!(next(&told[0]), METHOD);
        assert_eq!(
            w.events("returned")[0].1,
            format!("returned:{task}:conflict:1")
        );
        // The next commit that conflicts, and the same one after it was clear, are news.
        w.look(&monitor, conflict(), "h2", Ci::Pending);
        assert_eq!(w.told(&task).len(), 2);
        let clear = PrDetails {
            mergeable: Mergeable::Mergeable,
            ..PrDetails::default()
        };
        w.look(&monitor, clear, "h2", Ci::Pending);
        assert_eq!(w.told(&task).len(), 2);
        w.look(&monitor, conflict(), "h2", Ci::Pending);
        assert_eq!(w.told(&task).len(), 3);
    });
}

#[test]
fn a_report_with_the_same_conflict_is_refused_and_a_new_commit_is_not() {
    each(|w| {
        let task = w.add("a", "one", None);
        let unit = w.planned(&task);
        let monitor = w.report(&task, 12);
        w.look(&monitor, conflict(), "h1", Ci::Pending);
        let at = wall_ms();
        w.store_read(&monitor, conflict(), "h1", Ci::Passing);
        let refused = reported(&w.env(), &unit, at).unwrap_err();
        assert_eq!(refused.code, "conflict_not_resolved");
        for named in ["repo#12", "h1", METHOD] {
            assert!(refused.message.contains(named), "{}", refused.message);
        }
        assert_eq!(w.stored(&task).reported_at, None);
        assert_eq!(w.phase(&task), "implement");
        // GitHub computes it anew: the pull request is named all the same.
        let at = wall_ms();
        w.store_read(&monitor, PrDetails::default(), "h1", Ci::Passing);
        let refused = reported(&w.env(), &unit, at).unwrap_err();
        assert_eq!(refused.code, "conflict_not_resolved");
        assert!(refused.message.contains("repo#12"), "{}", refused.message);
        let at = wall_ms();
        w.store_read(&monitor, PrDetails::default(), "h2", Ci::Pending);
        reported(&w.env(), &unit, at).unwrap();
        assert_eq!(w.phase(&task), "ci");
    });
}

#[test]
fn a_report_with_the_same_checks_and_conflict_names_both() {
    each(|w| {
        let task = w.add("a", "one", None);
        let unit = w.planned(&task);
        let monitor = w.report(&task, 12);
        w.look(&monitor, failed(conflict()), "h1", Ci::Failing);
        let at = wall_ms();
        w.store_read(&monitor, failed(conflict()), "h1", Ci::Failing);
        let refused = reported(&w.env(), &unit, at).unwrap_err();
        assert_eq!(refused.code, "checks_still_failed");
        for named in ["build", METHOD] {
            assert!(refused.message.contains(named), "{}", refused.message);
        }
    });
}

#[test]
fn a_report_that_is_read_later_and_still_conflicts_is_told_once() {
    each(|w| {
        let task = w.add("a", "one", None);
        w.planned(&task);
        let monitor = w.report(&task, 12);
        w.look(&monitor, conflict(), "h1", Ci::Pending);
        w.prs_read_later(&task);
        assert_eq!(w.told(&task).len(), 1);
        w.look(&monitor, conflict(), "h1", Ci::Pending);
        w.advance();
        boot(&w.env()).unwrap();
        assert_eq!(w.phase(&task), "implement");
        let told = w.told(&task);
        assert_eq!(told.len(), 2, "{told:?}");
        assert_eq!(told[1]["cause"], "conflict_not_resolved");
        assert_eq!(told[1]["prs"][0]["base"], "release/2");
        assert_eq!(next(&told[1]), METHOD);
    });
}

/// The process ends after the board is stored and before it tells: the boot builds the message from what
/// was stored, not from the check that runs again.
#[test]
fn a_return_told_at_the_next_boot_names_what_it_rested_on() {
    each(|w| {
        let task = w.add("a", "one", None);
        w.planned(&task);
        let monitor = w.report(&task, 12);
        w.store_read(&monitor, failed(conflict()), "h1", Ci::Failing);
        w.stops_before_it_tells();
        assert_eq!(w.phase(&task), "implement");
        assert_eq!(w.told(&task).len(), 0);
        w.store_read(&monitor, conflict(), "h1", Ci::Pending);
        for _ in 0..2 {
            boot(&w.env()).unwrap();
        }
        let told = w.told(&task);
        assert_eq!(told.len(), 1, "{told:?}");
        assert_eq!(told[0]["prs"][0]["checks"][0]["name"], "build");
        assert_eq!(told[0]["prs"][0]["conflict"], true);
        assert!(next(&told[0]).contains(METHOD), "{told:?}");
    });
}

#[test]
fn a_conflict_at_work_that_was_not_told_is_told_at_the_next_boot() {
    each(|w| {
        let task = w.add("a", "one", None);
        let (_, monitor) = w.at_work(&task);
        w.store_read(&monitor, conflict(), "h1", Ci::Pending);
        w.stops_before_it_tells();
        assert_eq!(w.told(&task).len(), 0);
        for _ in 0..2 {
            boot(&w.env()).unwrap();
        }
        let told = w.told(&task);
        assert_eq!(told.len(), 1, "{told:?}");
        assert_eq!(told[0]["prs"][0]["base"], "release/2");
        assert_eq!(next(&told[0]), METHOD);
    });
}

#[test]
fn the_answer_about_failed_checks_names_the_conflict_that_came_meanwhile() {
    each(|w| {
        let task = w.add("a", "one", None);
        let (_, monitor) = w.at_the_bounce_limit(&task);
        let before = w.told(&task).len();
        w.look(&monitor, failed(conflict()), "h3", Ci::Failing);
        assert_eq!(w.told(&task).len(), before, "the user is asked");
        let request = w.bounce_question().0.message.request_id;
        let env = MessageEnv {
            messages: &w.messages,
            units: &*w.units,
            now: w.now,
        };
        let asked = ["c1".to_owned()];
        answer_question::by_user(&env, &asked, &request, "jo", Some("go on"), None).unwrap();
        w.advance();
        w.advance();
        let told = w.told(&task);
        assert_eq!(told.len(), before + 1, "{told:?}");
        let pr = &told[before]["prs"][0];
        assert_eq!(
            (&pr["checks"][0]["name"], &pr["conflict"]),
            (&json!("build"), &json!(true))
        );
        assert!(next(&told[before]).contains(METHOD), "{told:?}");
    });
}
