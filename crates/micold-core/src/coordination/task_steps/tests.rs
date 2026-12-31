use std::collections::BTreeSet;
use std::path::PathBuf;

use serde_json::{json, Value};

use super::*;

const AT: u64 = 1_800_000_000_000;

fn example(path: &str) -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../flow/tests")
        .join(path);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn journal(kind: &str) -> StepsReport {
    StepsReport::from_journal(&example(&format!("steps/{kind}.json"))).unwrap()
}

/// A journal that `change` was made to.
fn changed(kind: &str, change: impl FnOnce(&mut Value)) -> Result<StepsReport, Unusable> {
    let mut value: Value = serde_json::from_str(&example(&format!("steps/{kind}.json"))).unwrap();
    change(&mut value);
    StepsReport::from_journal(&value.to_string())
}

mod reading {
    use super::*;

    /// Kind, step, result, code, value, reason.
    type Row = (
        &'static str,
        &'static str,
        StepOutcome,
        Option<&'static str>,
        Option<&'static str>,
        Option<&'static str>,
    );

    #[test]
    fn each_kind_of_result_that_the_flow_program_writes_is_read() {
        use StepOutcome::{DidNotApply, Failed, Passed, Stopped};
        let own = Some("the compiler is missing");
        let changed = "the commit, or a file, changed again after it had passed; after 3 attempts the coordinator decides";
        let review_changed =
            "the commit or a file changed during the review, so its verdict does not count";
        #[rustfmt::skip]
        let rows: Vec<Row> = vec![
            ("passed", "check/1", Passed, None, None, None),
            ("failed-exit", "check/1", Failed, Some("exit"), Some("1"), Some("it ended with 1")),
            ("stopped-third-failure", "check/1", Stopped, Some("exit"), Some("1"), Some("it ended with 1")),
            ("stopped-could-not-run", "check/1", Stopped, Some("could_not_run"), Some("77"), Some("it could not run, it ended with 77")),
            ("stopped-signal", "check/1", Stopped, Some("could_not_run"), Some("-9"), Some("it could not run, signal 9 ended it")),
            ("stopped-time-limit", "build/1", Stopped, Some("time_limit"), Some("120"), Some("it took longer than its limit of 120 minutes")),
            ("failed-cut-off", "check/1", Failed, Some("cut_off"), None, Some("it was cut off")),
            ("failed-cut-off-with-its-session", "check/1", Failed, Some("cut_off"), None, Some("it was cut off with its session")),
            ("failed-changes", "review/1", Failed, Some("changes"), None, Some("the reviewer asks for changes")),
            ("failed-review-changed", "review/1", Failed, Some("review_changed"), None, Some(review_changed)),
            ("stopped-commit-changed", "check/1", Stopped, Some("commit_changed"), None, Some(changed)),
            ("failed-own-words", "build/1", Failed, None, None, own),
            ("did-not-apply", "check/1", DidNotApply, Some("labels"), Some("Docs, guide"), Some("the issue has none of the labels Docs, guide")),
            ("did-not-apply", "check/2", DidNotApply, Some("paths"), Some("docs/**, *.md"), Some("no changed file matches docs/**, *.md")),
            ("did-not-apply", "check/3", DidNotApply, Some("flow"), Some("bug"), Some("the flow is default, not bug")),
            ("did-not-apply-replaced", "review/2", DidNotApply, Some("replaced"), Some("review/1"), Some("review/1 takes its place")),
            ("passed-uncommitted", "check/1", Passed, None, None, None),
            ("under-way", "build/1", Passed, None, None, None),
            ("back-to-plan", "write-plan/1", Passed, None, None, None),
            ("returned", "open-pr/1", Passed, None, None, None),
            ("before-results", "review/2", Failed, None, None, Some("the reviewer asks for changes")),
        ];
        for (kind, step, result, code, value, reason) in &rows {
            let read = &journal(kind).results[*step];
            assert_eq!(
                (
                    read.result,
                    read.code.as_deref(),
                    read.value.as_deref(),
                    read.reason.as_deref()
                ),
                (*result, *code, *value, *reason),
                "{kind}"
            );
        }
        let folder = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../flow/tests/steps");
        let there: BTreeSet<String> = std::fs::read_dir(folder)
            .unwrap()
            .map(|file| file.unwrap().path())
            .map(|path| path.file_stem().unwrap().to_str().unwrap().to_owned())
            .collect();
        let known = rows.iter().map(|row| row.0.to_owned()).collect();
        assert_eq!(there, known, "each example has a row here");
    }

    #[test]
    fn the_rest_of_a_journal_is_read() {
        let passed = journal("passed");
        assert_eq!((passed.began, passed.changes), (AT, 11));
        assert_eq!(
            (passed.column.as_str(), passed.planned),
            ("implement", false)
        );
        assert_eq!((passed.current, passed.stopped), (None, None));
        let check = &passed.results["check/1"];
        assert_eq!((check.at, check.clean, check.cut), (Some(AT), true, false));
        assert_eq!(Some(&check.found[0].heads), check.heads.as_ref());

        let stopped = journal("stopped-third-failure");
        assert_eq!(stopped.stopped.as_deref(), Some("check/1"));
        assert_eq!(stopped.attempts["check/1"], 3);

        let current = journal("under-way").current.unwrap();
        assert_eq!((current.id.as_str(), current.clean), ("review/1", true));
        assert!(current.heads.is_some());
        assert!((current.since - 1_800_000_000.0).abs() < f64::EPSILON);
        assert!(journal("back-to-plan").planned);
        assert_eq!(journal("returned").returned.as_deref(), Some("on-red"));
        assert_eq!(journal("before-results").results["check/1"].at, None);
        assert_eq!(
            journal("stopped-commit-changed").results["check/1"]
                .found
                .len(),
            4
        );
    }

    #[test]
    fn nothing_else_of_the_journal_is_told_and_another_process_reads_it_back() {
        let text = example("steps/stopped-could-not-run.json");
        assert!(text.contains("printed by the command"), "its stop has it");
        let report = StepsReport::from_journal(&text).unwrap();
        let told = serde_json::to_string(&report).unwrap();
        for not in [
            "printed by the command",
            "\"log\"",
            "\"marks\"",
            "\"launch\"",
        ] {
            assert!(!told.contains(not), "{not}: {told}");
        }
        assert_eq!(StepsReport::read(&told).unwrap(), report);
        assert!(!report.results.is_empty());
    }

    #[test]
    fn a_longer_text_is_cut_and_says_so() {
        for (length, cut) in [(MOST_TEXT, false), (MOST_TEXT + 1, true)] {
            let long = "ż".repeat(length);
            let report = changed("failed-exit", |journal| {
                let check = &mut journal["results"]["check/1"];
                check["reason"] = json!(long);
                check["found"][0]["reason"] = json!(long);
                journal["results"]["build/1"]["value"] = json!(long);
            })
            .unwrap();
            let check = &report.results["check/1"];
            let kept = Some("ż".repeat(MOST_TEXT));
            assert_eq!((&check.reason, check.cut), (&kept, cut));
            assert_eq!((&check.found[0].reason, check.found[0].cut), (&kept, cut));
            let build = &report.results["build/1"];
            assert_eq!((&build.value, build.cut), (&kept, cut));
        }
        let read = StepsReport {
            results: journal("failed-exit").results,
            ..StepsReport::default()
        };
        let mut told = serde_json::to_value(read).unwrap();
        told["results"]["check/1"]["reason"] = json!("x".repeat(MOST_TEXT + 1));
        let read = StepsReport::read(&told.to_string()).unwrap();
        assert!(
            read.results["check/1"].cut,
            "nobody trusts the daemon with it"
        );
    }

    #[test]
    fn a_report_over_the_limit_is_neither_written_nor_read() {
        let mut told = journal("passed");
        let one = told.results.values().next().unwrap().clone();
        assert!(told.write().is_ok());
        for step in 0..MOST_REPORT / 1000 {
            let mut one = one.clone();
            one.reason = Some("x".repeat(MOST_TEXT));
            told.results.insert(format!("step/{step}"), one);
        }
        let why = told.write().unwrap_err().to_string();
        assert!(why.contains("over 4 MiB"), "{why}");
        let text = serde_json::to_string(&told).unwrap();
        assert!(StepsReport::read(&text).is_err());
    }

    #[test]
    fn a_journal_that_tells_no_steps_is_refused() {
        let gone = |key: &'static str| {
            changed("passed", move |journal| {
                journal.as_object_mut().unwrap().remove(key);
            })
        };
        for key in ["results", "began", "format"] {
            assert!(matches!(gone(key), Err(Unusable::Malformed(_))), "{key}");
        }
        assert!(StepsReport::from_journal("no journal").is_err());
        assert!(StepsReport::from_journal(&example("bundles/1/journal.json")).is_err());
        // The worker can write the file as it likes.
        for stop in [json!("check/1"), json!([1]), json!({"id": 7})] {
            let _ = changed("passed", |journal| journal["stop"] = stop);
        }
        let newer = changed("passed", |journal| journal["format"] = json!(2));
        assert!(matches!(newer, Err(Unusable::Format { format: 2, .. })));
    }
}

/// The flow of the example with these actions.
fn flow(actions: Value) -> TaskFlow {
    let mut value: Value = serde_json::from_str(&example("bundles/1/bundle.json")).unwrap();
    value["actions"] = actions;
    TaskFlow::read(&value.to_string()).unwrap()
}

fn context(fast_path: bool) -> TaskContext {
    let mut context = TaskContext::read(&example("bundles/1/context.json")).unwrap();
    context.fast_path = fast_path;
    context
}

fn action(name: &str, column: &str, parts: &[&str]) -> Value {
    let steps: Vec<Value> = parts
        .iter()
        .enumerate()
        .map(|(at, part)| {
            json!({"id": format!("{name}/{}", at + 1), "name": part, "kind": "command", "part": part})
        })
        .collect();
    json!({"action": name, "column": column, "skipped": null, "steps": steps})
}

/// The light preset with a check.
fn light() -> TaskFlow {
    flow(json!([
        action("ready", "todo", &["default"]),
        action("prepare", "todo", &[]),
        action("write-plan", "plan", &["default"]),
        action("build", "implement", &["default"]),
        action("check", "implement", &["replace"]),
        action("review", "implement", &["default"]),
        action("open-pr", "implement", &["default"]),
        action("on-red", "implement", &["default"]),
        action("on-changes", "implement", &["default"]),
        action("on-conflict", "implement", &["default"]),
        action("hand-off", "done", &["default"]),
    ]))
}

fn heads(shop: &str) -> Heads {
    Heads::from([("shop".to_owned(), shop.to_owned())])
}

/// A result for a commit of `shop`, found when nothing was uncommitted.
fn result(result: StepOutcome, commit: &str, clean: bool) -> StepResult {
    let failed = matches!(result, StepOutcome::Failed | StepOutcome::Stopped);
    let reason = failed.then(|| "it ended with 1".to_owned());
    let found = FoundResult {
        result,
        at: Some(AT),
        heads: heads(commit),
        code: failed.then(|| "exit".to_owned()),
        value: failed.then(|| "1".to_owned()),
        reason: reason.clone(),
        cut: false,
    };
    StepResult {
        result,
        at: Some(AT),
        code: failed.then(|| "exit".to_owned()),
        value: failed.then(|| "1".to_owned()),
        reason,
        cut: false,
        heads: Some(heads(commit)),
        clean,
        found: if clean { vec![found] } else { vec![] },
    }
}

/// A result with what was found before it.
fn after(mut last: StepResult, before: Vec<StepResult>) -> StepResult {
    let mut found: Vec<FoundResult> = before.into_iter().flat_map(|one| one.found).collect();
    found.append(&mut last.found);
    last.found = found;
    last
}

fn report(column: &str, results: Vec<(&str, StepResult)>) -> StepsReport {
    StepsReport {
        began: 1,
        changes: 1,
        column: column.to_owned(),
        results: results
            .into_iter()
            .map(|(id, result)| (id.to_owned(), result))
            .collect(),
        ..StepsReport::default()
    }
}

fn in_hand(id: &str, commit: &str) -> Option<CurrentStep> {
    Some(CurrentStep {
        id: id.to_owned(),
        since: 1_800_000_000.5,
        heads: Some(heads(commit)),
        clean: true,
    })
}

fn step<'a>(view: &'a StepsView, id: &str) -> &'a StepView {
    let mut steps = view.actions.iter().flat_map(|action| &action.steps);
    steps
        .find(|step| step.id == id)
        .unwrap_or_else(|| panic!("no step {id}"))
}

mod states {
    use super::StepOutcome::{DidNotApply, Failed, Passed, Stopped};
    use super::*;

    fn left_out(why: LeftOut) -> StepState {
        StepState::LeftOut { why }
    }

    #[test]
    fn each_action_and_step_stands_in_the_order_of_the_flow() {
        let seen = view(&light(), &context(false), &StepsReport::default()).unwrap();
        let actions: Vec<&str> = seen.actions.iter().map(|one| one.action.as_str()).collect();
        assert_eq!(
            actions,
            [
                "ready",
                "prepare",
                "write-plan",
                "build",
                "check",
                "review",
                "open-pr",
                "on-red",
                "on-changes",
                "on-conflict",
                "hand-off"
            ]
        );
        assert_eq!(seen.standing, None);
        assert_eq!(seen.actions[1].state, ActionState::NothingToDo);
        assert_eq!(seen.actions[4].column, "implement");
        assert_eq!(seen.actions[4].state, ActionState::Runs);
        let check = step(&seen, "check/1");
        assert_eq!(
            (check.name.as_str(), check.kind.as_str()),
            ("replace", "command")
        );
        assert_eq!(
            (check.part, check.state),
            (StepPart::Replace, StepState::NotReached)
        );
    }

    #[test]
    fn the_last_result_with_all_that_is_known_of_it() {
        let mut told = report(
            "implement",
            vec![
                ("ready/1", result(Passed, "a", true)),
                ("build/1", result(Failed, "a", true)),
                ("check/1", result(Stopped, "a", false)),
                ("review/1", result(DidNotApply, "a", true)),
            ],
        );
        told.stopped = Some("check/1".to_owned());
        told.attempts.insert("check/1".to_owned(), 3);
        let seen = view(&light(), &context(false), &told).unwrap();
        for (id, state) in [
            ("ready/1", StepState::Passed),
            ("build/1", StepState::Failed),
            ("check/1", StepState::Stopped),
            ("review/1", StepState::DidNotApply),
        ] {
            assert_eq!(step(&seen, id).state, state, "{id}");
        }
        let check = step(&seen, "check/1");
        assert_eq!(
            (check.at, check.attempts, check.clean),
            (Some(AT), 3, false)
        );
        assert_eq!(check.code.as_deref(), Some("exit"));
        assert_eq!(check.value.as_deref(), Some("1"));
        assert_eq!(check.reason.as_deref(), Some("it ended with 1"));
        let commit = StepCommit {
            repository: "shop".to_owned(),
            commit: "a".to_owned(),
        };
        assert_eq!(check.commits, [commit]);
        let standing = seen.standing.unwrap();
        assert_eq!(
            (
                standing.action.as_str(),
                standing.step.as_str(),
                standing.name.as_str(),
                standing.stopped
            ),
            ("check", "check/1", "replace", true)
        );
    }

    #[test]
    fn the_step_in_hand_is_under_way_whatever_it_was_before() {
        let mut told = report("implement", vec![("check/1", result(Failed, "a", true))]);
        told.current = in_hand("check/1", "b");
        told.attempts.insert("check/1".to_owned(), 1);
        let seen = view(&light(), &context(false), &told).unwrap();
        let check = step(&seen, "check/1");
        assert_eq!((check.state, check.attempts), (StepState::UnderWay, 1));
        assert_eq!(check.at, Some(1_800_000_000_500));
        assert_eq!((check.commits[0].commit.as_str(), check.clean), ("b", true));
        assert_eq!(
            (&check.reason, &check.code),
            (&None, &None),
            "that was the attempt before"
        );
        assert_eq!(check.found.len(), 1);
        let standing = seen.standing.unwrap();
        assert_eq!(
            (standing.step.as_str(), standing.stopped),
            ("check/1", false)
        );
    }

    #[test]
    fn a_step_that_the_task_does_not_go_through_is_left_out() {
        let all = ["on-red/1", "on-changes/1", "on-conflict/1"];
        let whys = [LeftOut::Red, LeftOut::Changes, LeftOut::Conflict];
        for returned in [
            None,
            Some("on-red"),
            Some("on-changes"),
            Some("on-conflict"),
        ] {
            let mut told = report("implement", vec![]);
            told.returned = returned.map(str::to_owned);
            let seen = view(&light(), &context(false), &told).unwrap();
            for (id, why) in all.iter().zip(whys) {
                let back = returned.is_some_and(|action| id.starts_with(action));
                let state = if back {
                    StepState::NotReached
                } else {
                    left_out(why)
                };
                assert_eq!(step(&seen, id).state, state, "{id} of {returned:?}");
            }
            let on_red = &seen.actions[7].state;
            let left = ActionState::LeftOut { why: LeftOut::Red };
            assert_eq!(*on_red == left, returned != Some("on-red"));
        }
    }

    #[test]
    fn the_fast_path_leaves_plan_out_until_the_task_goes_back_to_it() {
        let state = |fast_path, planned, column| {
            let told = StepsReport {
                planned,
                ..report(column, vec![])
            };
            step(
                &view(&light(), &context(fast_path), &told).unwrap(),
                "write-plan/1",
            )
            .state
        };
        for column in ["todo", "implement", "done"] {
            assert_eq!(
                state(true, false, column),
                left_out(LeftOut::FastPath),
                "{column}"
            );
        }
        assert_eq!(state(true, true, "plan"), StepState::NotReached);
        assert_eq!(state(true, true, "implement"), left_out(LeftOut::PassedBy));
        assert_eq!(state(false, false, "todo"), StepState::NotReached);
        let nothing = view(&light(), &context(true), &StepsReport::default()).unwrap();
        assert_eq!(
            step(&nothing, "write-plan/1").state,
            left_out(LeftOut::FastPath)
        );
    }

    #[test]
    fn a_step_of_an_earlier_column_without_a_result_was_passed_by() {
        let seen = view(&light(), &context(false), &report("implement", vec![])).unwrap();
        for (id, state) in [
            ("ready/1", left_out(LeftOut::PassedBy)),
            ("write-plan/1", left_out(LeftOut::PassedBy)),
            ("build/1", StepState::NotReached),
            ("hand-off/1", StepState::NotReached),
        ] {
            assert_eq!(step(&seen, id).state, state, "{id}");
        }
        assert_eq!(
            seen.actions[0].state,
            ActionState::LeftOut {
                why: LeftOut::PassedBy
            }
        );
        let done = view(&light(), &context(false), &report("done", vec![])).unwrap();
        assert_eq!(step(&done, "on-red/1").state, left_out(LeftOut::Red));
        let was_red = report("done", vec![("on-red/1", result(Passed, "a", true))]);
        let seen = view(&light(), &context(false), &was_red).unwrap();
        assert_eq!(step(&seen, "on-red/1").state, StepState::Passed);
        assert_eq!(seen.actions[7].state, ActionState::Runs);
    }

    #[test]
    fn a_skipped_action_keeps_the_steps_around_it() {
        let mut review = action("review", "implement", &["before", "after"]);
        review["skipped"] = json!("the pull request is reviewed on GitHub");
        let mut plan = action("write-plan", "plan", &[]);
        plan["skipped"] = json!("no plans");
        let told = report("implement", vec![("review/1", result(Passed, "a", true))]);
        let seen = view(&flow(json!([plan, review])), &context(false), &told).unwrap();
        let reason = |text: &str| ActionState::Skipped {
            reason: text.to_owned(),
        };
        assert_eq!(seen.actions[0].state, reason("no plans"));
        assert_eq!(
            seen.actions[1].state,
            reason("the pull request is reviewed on GitHub")
        );
        assert_eq!(step(&seen, "review/1").state, StepState::Passed);
        assert_eq!(step(&seen, "review/2").state, StepState::NotReached);
    }

    #[test]
    fn the_default_step_is_replaced_once_a_step_in_its_place_passed() {
        let both = flow(json!([action(
            "review",
            "implement",
            &["replace", "default"]
        )]));
        let state = |results| {
            let seen = view(&both, &context(false), &report("implement", results)).unwrap();
            let own = step(&seen, "review/2");
            (own.state, own.code.clone(), own.value.clone())
        };
        let text = |text: &str| Some(text.to_owned());
        let replaced = (StepState::DidNotApply, text("replaced"), text("review/1"));
        assert_eq!(
            state(vec![("review/1", result(Passed, "a", true))]),
            replaced
        );
        let older = ("review/2", result(Passed, "a", true));
        assert_eq!(
            state(vec![("review/1", result(Passed, "b", true)), older.clone()]),
            replaced
        );
        let not = vec![("review/1", result(DidNotApply, "b", true)), older];
        assert_eq!(state(not), (StepState::Passed, None, None));
        let failed = vec![("review/1", result(Failed, "a", true))];
        assert_eq!(state(failed), (StepState::NotReached, None, None));
    }

    #[test]
    fn what_the_flow_program_wrote_for_the_flow_of_its_example() {
        let example_flow = TaskFlow::read(&example("bundles/1/bundle.json")).unwrap();
        let seen = view(&example_flow, &context(false), &journal("before-results")).unwrap();
        for (id, state) in [
            ("write-plan/1", StepState::Passed),
            ("check/1", StepState::Passed),
            ("review/1", StepState::Passed),
            ("review/2", StepState::UnderWay),
            ("review/3", StepState::NotReached),
        ] {
            assert_eq!(step(&seen, id).state, state, "{id}");
        }
        let commit = step(&seen, "check/1").commits[0].commit.clone();
        let names: Vec<String> = missing(&seen, "shop", &commit)
            .into_iter()
            .map(|one| one.id)
            .collect();
        assert_eq!(
            names,
            ["review/2", "review/3", "review/4"],
            "check and the first passed for it"
        );
    }

    #[test]
    fn a_flow_whose_steps_cannot_be_read_is_an_error() {
        let mut check = action("check", "implement", &["replace"]);
        check["steps"][0]["part"] = json!("beside");
        let seen = view(
            &flow(json!([check])),
            &context(false),
            &StepsReport::default(),
        );
        assert!(matches!(seen, Err(Unusable::Malformed(_))), "{seen:?}");
    }

    #[test]
    fn a_card_reads_the_standing_step_and_how_many_passed() {
        let mut told = report(
            "implement",
            vec![("build/1", result(StepOutcome::Passed, "a", true))],
        );
        told.planned = true;
        told.current = in_hand("review/1", "a");
        let short = |told: &StepsReport| {
            let view = view(&light(), &context(false), told).unwrap();
            serde_json::to_value(view.short()).unwrap()
        };
        let under_way = short(&told);
        let review =
            json!({"action": "review", "step": "review/1", "name": "default", "stopped": false});
        assert_eq!(under_way["standing"], review);
        assert_eq!(under_way["passed"], 1);
        let all = view(&light(), &context(false), &told).unwrap();
        let all = all.actions.iter().flat_map(|action| &action.steps);
        let gone_through = all.filter(|step| !matches!(step.state, StepState::LeftOut { .. }));
        assert_eq!(under_way["total"], gone_through.count());

        let mut why = result(StepOutcome::Stopped, "a", true);
        (why.code, why.value) = (Some("exit".into()), Some("1".into()));
        (why.reason, why.cut) = (Some("it ended with 1".into()), true);
        told.results.insert("review/1".into(), why);
        (told.current, told.stopped) = (None, Some("review/1".into()));
        let stopped = short(&told);
        assert_eq!(
            stopped["standing"],
            json!({"action": "review", "step": "review/1", "name": "default", "stopped": true,
                "code": "exit", "value": "1", "reason": "it ended with 1", "cut": true})
        );
        told.stopped = None;
        assert_eq!(short(&told)["standing"], Value::Null);
    }

    #[test]
    fn a_client_does_not_get_what_was_found_for_earlier_commits() {
        let told = report(
            "implement",
            vec![("review/1", result(StepOutcome::Passed, "a", true))],
        );
        let view = view(&light(), &context(false), &told).unwrap();
        assert!(!step(&view, "review/1").found.is_empty());
        let sent = view.clone().for_client();
        assert!(step(&sent, "review/1").found.is_empty());
        assert_eq!(
            step(&sent, "review/1").commits,
            step(&view, "review/1").commits
        );
    }

    #[test]
    fn a_stored_view_reads_back() {
        let told = report("implement", vec![("check/1", result(Passed, "a", true))]);
        let seen = view(&light(), &context(false), &told).unwrap();
        assert_eq!(step(&seen, "check/1").found.len(), 1);
        let text = serde_json::to_string(&seen).unwrap();
        assert_eq!(serde_json::from_str::<StepsView>(&text).unwrap(), seen);
    }
}

mod rule {
    use super::StepOutcome::{DidNotApply, Failed, Passed, Stopped};
    use super::*;

    /// What is missing for commit `new` of `shop`.
    fn ids(flow: &TaskFlow, told: &StepsReport) -> Vec<(String, StepKnown)> {
        missing(&view(flow, &context(false), told).unwrap(), "shop", "new")
            .into_iter()
            .map(|one| (one.id, one.known))
            .collect()
    }

    fn known(result: Option<StepResult>, current: bool) -> Option<StepKnown> {
        let check = flow(json!([action("check", "implement", &["replace"])]));
        let mut told = report(
            "implement",
            result.map(|one| ("check/1", one)).into_iter().collect(),
        );
        told.current = current.then(|| in_hand("check/1", "newer").unwrap());
        let mut found = ids(&check, &told);
        assert!(found.len() <= 1);
        found.pop().map(|(_, known)| known)
    }

    fn some(text: &str) -> Option<String> {
        Some(text.to_owned())
    }

    #[test]
    fn what_is_known_of_a_missing_step() {
        let reason = some("it ended with 1");
        let failed = |commit| StepKnown::Failed {
            code: some("exit"),
            value: some("1"),
            reason: reason.clone(),
            cut: false,
            commit,
        };
        let stopped = |commit| StepKnown::Stopped {
            code: some("exit"),
            value: some("1"),
            reason: reason.clone(),
            cut: false,
            commit,
        };
        let other = |result, commit| StepKnown::OtherCommit { result, commit };
        let uncommitted = |result| StepKnown::Uncommitted { result };
        let untold = |of| StepResult {
            heads: None,
            clean: false,
            found: vec![],
            ..result(of, "", false)
        };
        #[rustfmt::skip]
        let rows = vec![
            ("never ran", None, false, Some(StepKnown::NeverRan)),
            ("under way", None, true, Some(StepKnown::UnderWay)),
            ("under way after a failure", Some(result(Failed, "new", true)), true, Some(StepKnown::UnderWay)),
            ("passed", Some(result(Passed, "new", true)), false, None),
            ("did not apply", Some(result(DidNotApply, "new", true)), false, None),
            ("failed", Some(result(Failed, "new", true)), false, Some(failed(some("new")))),
            ("stopped", Some(result(Stopped, "new", true)), false, Some(stopped(some("new")))),
            ("failed for another", Some(result(Failed, "old", true)), false, Some(failed(some("old")))),
            ("stopped for another", Some(result(Stopped, "old", true)), false, Some(stopped(some("old")))),
            ("failed beside a file", Some(result(Failed, "new", false)), false, Some(failed(some("new")))),
            ("failed, commit untold", Some(untold(Failed)), false, Some(failed(None))),
            ("passed for another", Some(result(Passed, "old", true)), false, Some(other(Passed, some("old")))),
            ("did not apply for another", Some(result(DidNotApply, "old", true)), false, Some(other(DidNotApply, some("old")))),
            ("passed for another beside a file", Some(result(Passed, "old", false)), false, Some(other(Passed, some("old")))),
            ("passed, commit untold", Some(untold(Passed)), false, Some(other(Passed, None))),
            ("passed beside a file", Some(result(Passed, "new", false)), false, Some(uncommitted(Passed))),
            ("did not apply beside a file", Some(result(DidNotApply, "new", false)), false, Some(uncommitted(DidNotApply))),
            // What was found for the commit counts, whatever came after it.
            ("passed, then again beside a file", Some(after(result(Failed, "new", false), vec![result(Passed, "new", true)])), false, None),
            ("passed, then failed for a later one", Some(after(result(Failed, "newer", true), vec![result(Passed, "new", true)])), false, None),
            ("passed, and under way for a later one", Some(result(Passed, "new", true)), true, None),
            ("failed, then passed for a later one", Some(after(result(Passed, "newer", true), vec![result(Failed, "new", true)])), false, Some(failed(some("new")))),
            ("passed, then stopped on it", Some(after(result(Stopped, "new", true), vec![result(Passed, "old", true)])), false, Some(stopped(some("new")))),
        ];
        for (name, last, current, expected) in rows {
            assert_eq!(known(last, current), expected, "{name}");
        }
    }

    #[test]
    fn the_newest_of_what_was_found_for_the_commit_counts() {
        // Two sets of commits have the same one of `shop` when only the other repository moved.
        let mut last = after(
            result(Failed, "new", true),
            vec![result(Passed, "new", true)],
        );
        assert!(matches!(
            known(Some(last.clone()), false),
            Some(StepKnown::Failed { .. })
        ));
        last.found.reverse();
        assert_eq!(known(Some(last), false), None);
    }

    #[test]
    fn a_missing_step_says_which_it_is() {
        let seen = view(&light(), &context(false), &report("implement", vec![])).unwrap();
        let all = missing(&seen, "shop", "new");
        let names: Vec<(&str, &str, &str)> = all
            .iter()
            .map(|one| (one.action.as_str(), one.id.as_str(), one.name.as_str()))
            .collect();
        assert_eq!(
            names,
            [
                ("check", "check/1", "replace"),
                ("review", "review/1", "default")
            ],
            "of check and review alone"
        );
        let written = serde_json::to_value(&all[1]).unwrap();
        assert_eq!(
            written,
            json!({"action": "review", "id": "review/1", "name": "default", "known": {"kind": "never_ran"}})
        );
    }

    #[test]
    fn each_repository_has_its_own_commit() {
        let mut last = result(Passed, "new", true);
        last.found[0]
            .heads
            .insert("site".to_owned(), "s1".to_owned());
        last.heads = Some(last.found[0].heads.clone());
        let told = report("implement", vec![("check/1", last)]);
        let check = flow(json!([action("check", "implement", &["replace"])]));
        let seen = view(&check, &context(false), &told).unwrap();
        for (repository, commit, count) in [
            ("shop", "new", 0),
            ("site", "s1", 0),
            ("site", "new", 1),
            ("shop", "s1", 1),
            ("docs", "new", 1),
        ] {
            assert_eq!(
                missing(&seen, repository, commit).len(),
                count,
                "{repository} {commit}"
            );
        }
        let other = &missing(&seen, "site", "s2")[0].known;
        assert_eq!(
            *other,
            StepKnown::OtherCommit {
                result: Passed,
                commit: some("s1")
            }
        );
        let none = &missing(&seen, "docs", "s2")[0].known;
        assert_eq!(
            *none,
            StepKnown::OtherCommit {
                result: Passed,
                commit: None
            }
        );
    }

    #[test]
    fn a_step_in_the_place_of_the_default_one() {
        let both = flow(json!([action(
            "review",
            "implement",
            &["replace", "default"]
        )]));
        let names = |results| -> Vec<String> {
            let told = report("implement", results);
            ids(&both, &told).into_iter().map(|(id, _)| id).collect()
        };
        assert_eq!(
            names(vec![]),
            ["review/1"],
            "the replacing one is named, not the default one"
        );
        assert!(names(vec![("review/1", result(Passed, "new", true))]).is_empty());
        assert_eq!(
            names(vec![("review/1", result(Passed, "old", true))]),
            ["review/1"]
        );
        assert_eq!(
            names(vec![("review/1", result(Failed, "new", true))]),
            ["review/1"]
        );
        let not = || ("review/1", result(DidNotApply, "new", true));
        assert_eq!(names(vec![not()]), ["review/2"], "nothing takes its place");
        assert!(names(vec![not(), ("review/2", result(Passed, "new", true))]).is_empty());
        // The default one passed before the condition of the other matched.
        let old = ("review/2", result(Passed, "new", true));
        assert_eq!(
            names(vec![("review/1", result(Failed, "new", true)), old]),
            ["review/1"]
        );
    }

    #[test]
    fn the_steps_around_a_skipped_action_stay_required() {
        let mut review = action("review", "implement", &["before", "after"]);
        review["skipped"] = json!("reviewed on GitHub");
        let told = report("implement", vec![("review/2", result(Passed, "new", true))]);
        let left = ids(&flow(json!([review])), &told);
        assert_eq!(left, [("review/1".to_owned(), StepKnown::NeverRan)]);
        let mut review = action("review", "implement", &[]);
        review["skipped"] = json!("reviewed on GitHub");
        let around = action("open-pr", "implement", &["before", "default", "after"]);
        assert!(ids(&flow(json!([review, around])), &report("implement", vec![])).is_empty());
    }

    #[test]
    fn a_flow_without_required_steps_misses_none() {
        let hand_off = flow(json!([action("hand-off", "done", &["default"])]));
        assert!(ids(&hand_off, &StepsReport::default()).is_empty());
        assert!(!requires_steps(&hand_off));
        let empty = flow(json!([
            action("check", "implement", &[]),
            action("review", "implement", &[])
        ]));
        assert!(ids(&empty, &StepsReport::default()).is_empty());
        assert!(!requires_steps(&empty) && requires_steps(&light()));
        // A step of the project's own around a skipped review.
        let around = flow(json!([action("review", "implement", &["before"])]));
        assert!(requires_steps(&around));
    }
}

/// A preset with named flows (#3062, contracts/runner.md, *Report and view*).
mod named {
    use super::*;

    fn step_json(id: &str, part: &str, flow: Value) -> Value {
        json!({"id": id, "name": id, "kind": "prompt", "part": part,
            "when": {"paths": [], "labels": [], "flow": flow}})
    }

    fn one(action: &str, column: &str, steps: Vec<Value>) -> Value {
        json!({"action": action, "column": column, "skipped": null, "steps": steps})
    }

    fn actions() -> Value {
        json!([
            one(
                "choose-flow",
                "todo",
                vec![step_json("choose-flow/1", "default", Value::Null)]
            ),
            one(
                "build",
                "implement",
                vec![
                    step_json("build/1", "default", json!("design")),
                    step_json("build/2", "default", json!(["bug", "chore"])),
                ]
            ),
            one(
                "check",
                "implement",
                vec![
                    step_json("check/1", "default", Value::Null),
                    step_json("check/2", "replace", json!("design")),
                ]
            ),
            one(
                "open-pr",
                "implement",
                vec![step_json("open-pr/1", "default", json!("design"))]
            ),
        ])
    }

    fn named() -> TaskFlow {
        let mut flow = flow(actions());
        flow.flows = vec!["bug".into(), "chore".into(), "design".into()];
        flow
    }

    fn told(chosen: Option<&str>) -> StepsReport {
        StepsReport {
            flow: chosen.map(str::to_owned),
            ..report("implement", vec![])
        }
    }

    fn rounds(clean: u32, changes: u32) -> ReviewRounds {
        ReviewRounds { clean, changes }
    }

    #[test]
    fn a_journal_tells_the_flow_and_the_rounds_and_default_is_no_flow() {
        let read = changed("passed", |journal| {
            journal["flow"] = json!("bug");
            journal["rounds"] = json!({"review/1": {"clean": 1, "changes": 2}});
        })
        .unwrap();
        assert_eq!(read.flow.as_deref(), Some("bug"));
        assert_eq!(read.rounds["review/1"], rounds(1, 2));
        assert_eq!(StepsReport::read(&read.write().unwrap()).unwrap(), read);
        let none = changed("passed", |journal| journal["flow"] = json!("default")).unwrap();
        assert_eq!((none.flow, none.rounds.len()), (None, 0));
    }

    #[test]
    fn before_the_choice_a_step_of_a_named_flow_waits_and_choose_flow_is_missing() {
        let seen = view(&named(), &context(false), &told(None)).unwrap();
        assert_eq!((seen.flow.as_deref(), seen.flows), (None, true));
        let left = StepState::LeftOut {
            why: LeftOut::NoFlowYet,
        };
        for id in ["build/1", "build/2", "check/2", "open-pr/1"] {
            assert_eq!(step(&seen, id).state, left, "{id}");
        }
        assert_eq!(step(&seen, "check/1").state, StepState::NotReached);
        let missing: Vec<_> = missing(&seen, "shop", "a")
            .into_iter()
            .map(|one| (one.id, one.known))
            .collect();
        let never = StepKnown::NeverRan;
        assert_eq!(
            missing,
            [
                ("choose-flow/1".to_owned(), never.clone()),
                ("check/1".to_owned(), never)
            ]
        );
    }

    #[test]
    fn a_step_of_another_flow_is_left_out_whatever_its_result_and_never_missing() {
        let mut told = told(Some("bug"));
        told.results
            .insert("check/2".to_owned(), result(StepOutcome::Passed, "a", true));
        told.results
            .insert("build/1".to_owned(), result(StepOutcome::Failed, "a", true));
        let seen = view(&named(), &context(false), &told).unwrap();
        assert_eq!(seen.flow.as_deref(), Some("bug"));
        let left = StepState::LeftOut {
            why: LeftOut::OtherFlow,
        };
        for id in ["build/1", "check/2", "open-pr/1"] {
            assert_eq!(step(&seen, id).state, left, "{id}");
        }
        assert_eq!(step(&seen, "build/2").state, StepState::NotReached);
        assert_eq!(
            step(&seen, "check/1").state,
            StepState::NotReached,
            "the passed step of another flow takes no place"
        );
        let ids: Vec<_> = missing(&seen, "shop", "a")
            .into_iter()
            .map(|one| one.id)
            .collect();
        assert_eq!(ids, ["check/1"]);
    }

    #[test]
    fn a_client_gets_no_step_of_another_flow_and_no_action_that_only_others_have() {
        for (chosen, kept) in [
            (
                Some("bug"),
                vec![("choose-flow", 1), ("build", 1), ("check", 1)],
            ),
            (
                Some("design"),
                vec![
                    ("choose-flow", 1),
                    ("build", 1),
                    ("check", 2),
                    ("open-pr", 1),
                ],
            ),
            (None, vec![("choose-flow", 1), ("check", 1)]),
        ] {
            let seen = view(&named(), &context(false), &told(chosen)).unwrap();
            let got: Vec<_> = seen
                .for_client()
                .actions
                .iter()
                .map(|action| (action.action.clone(), action.steps.len()))
                .collect();
            let kept: Vec<_> = kept.iter().map(|(a, n)| ((*a).to_owned(), *n)).collect();
            assert_eq!(got, kept, "{chosen:?}");
        }
    }

    #[test]
    fn the_card_names_the_flow_and_counts_only_its_steps() {
        let mut told = told(Some("bug"));
        told.results.insert(
            "choose-flow/1".to_owned(),
            result(StepOutcome::Passed, "a", true),
        );
        let short = view(&named(), &context(false), &told).unwrap().short();
        assert_eq!((short.flow.as_deref(), short.total), (Some("bug"), 3));
    }

    /// A preset with the one flow keeps its answers, though a project's step may name a flow.
    #[test]
    fn a_flow_of_format_1_leaves_no_step_out_for_its_name() {
        let seen = view(&flow(actions()), &context(false), &told(Some("design"))).unwrap();
        assert_eq!((seen.flow.as_deref(), seen.flows), (None, false));
        assert_eq!(step(&seen, "build/2").state, StepState::NotReached);
    }

    #[test]
    fn rounds_of_an_earlier_journal_or_start_are_added_once() {
        let of = |clean, changes| {
            let mut told = told(Some("bug"));
            told.rounds = BTreeMap::from([("review/1".to_owned(), rounds(clean, changes))]);
            view(&named(), &context(false), &told).unwrap()
        };
        let first = of(1, 1);
        let mut anew = of(0, 1);
        anew.carry_rounds(&first, false);
        assert_eq!(anew.rounds["review/1"], rounds(1, 2));
        let mut again = of(1, 1);
        again.carry_rounds(&anew, true);
        assert_eq!(again.rounds["review/1"], rounds(2, 2));
        let mut none = view(&named(), &context(false), &told(Some("bug"))).unwrap();
        none.carry_rounds(&again, false);
        assert_eq!(none.rounds["review/1"], rounds(2, 2));
        assert!(none.for_client().earlier.is_empty());
    }
}
