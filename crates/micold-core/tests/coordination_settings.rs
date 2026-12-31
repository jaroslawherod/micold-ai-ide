//! Coordinator-level settings with per-task overrides (#3247): the one resolver (FR-002), the
//! coordinator's values and the approval in force.

use micold_core::coordination::board::AutoFix;
use micold_core::coordination::settings::approval::Waiver;
use micold_core::coordination::settings::{
    resolve, Approval, CoordinatorSetting, CoordinatorSettings, InForce, Source, TaskSetting,
    TaskSettings,
};
use serde_json::json;

use Approval::{NotRequired, Required};

const PROJECT: &str = "remote:x/y";

fn from_project() -> Source {
    Source::Project {
        identity: PROJECT.into(),
    }
}

/// SC-001: task, else coordinator, else project, else the installation default, for every
/// combination of present and absent levels. Each level holds another value than the one below it.
#[test]
fn approval_takes_the_first_level_that_is_present() {
    for task in [None, Some(NotRequired), Some(Required)] {
        for coordinator in [None, Some(NotRequired), Some(Required)] {
            for project in [None, Some(NotRequired), Some(Required)] {
                let expected = match (task, coordinator, project) {
                    (Some(value), _, _) => (value, Source::Task),
                    (None, Some(value), _) => (value, Source::Coordinator),
                    (None, None, Some(value)) => (value, from_project()),
                    (None, None, None) => (Required, Source::Installation),
                };
                let found = resolve(
                    task,
                    coordinator,
                    project.map(|value| (PROJECT, value)),
                    Required,
                );
                assert_eq!(
                    (found.value, found.source),
                    expected,
                    "task {task:?}, coordinator {coordinator:?}, project {project:?}"
                );
            }
        }
    }
}

/// SC-001 and FR-019: auto-fix has no project level, and a coordinator's "on" is the installation
/// default.
#[test]
fn auto_fix_takes_the_task_then_a_coordinator_that_is_off_then_the_default() {
    for task in [AutoFix::Default, AutoFix::On, AutoFix::Off] {
        for coordinator in [true, false] {
            let settings = CoordinatorSettings::read([], coordinator).0;
            let expected = match (task, coordinator) {
                (AutoFix::On, _) => (true, Source::Task),
                (AutoFix::Off, _) => (false, Source::Task),
                (AutoFix::Default, false) => (false, Source::Coordinator),
                (AutoFix::Default, true) => (true, Source::Installation),
            };
            let InForce { value, source } = resolve(task.own(), settings.auto_fix, None, true);
            assert_eq!(
                (value, source),
                expected,
                "task {task:?}, coordinator {coordinator}"
            );
        }
    }
}

#[test]
fn a_coordinator_has_a_value_of_its_own_for_auto_fix_only_when_off() {
    assert_eq!(CoordinatorSettings::read([], false).0.auto_fix, Some(false));
    assert_eq!(CoordinatorSettings::read([], true).0.auto_fix, None);
}

#[test]
fn stored_rows_give_the_coordinators_values() {
    let (settings, unreadable) = CoordinatorSettings::read([("approval", "not_required")], true);
    assert_eq!(settings.approval, Some(NotRequired));
    assert!(unreadable.is_empty());
    let (settings, _) = CoordinatorSettings::read([("approval", "required")], true);
    assert_eq!(settings.approval, Some(Required));
    assert_eq!(CoordinatorSettings::read([], true).0.approval, None);
}

/// An unreadable value never loosens: the approval counts as required, anything else as absent.
#[test]
fn an_unreadable_stored_approval_is_required_and_any_other_value_is_absent() {
    let (settings, unreadable) = CoordinatorSettings::read([("approval", "maybe")], true);
    assert_eq!(settings.approval, Some(Required));
    assert_eq!(unreadable, ["approval"]);

    let (settings, unreadable) = CoordinatorSettings::read([("memory", "lots")], true);
    assert_eq!(settings, CoordinatorSettings::default());
    assert_eq!(unreadable, ["memory"]);
}

#[test]
fn stored_rows_give_a_tasks_overrides() {
    let (settings, unreadable) = TaskSettings::read([
        ("approval_required", "1700000000000"),
        ("approval_waived", r#"{"prs":["o/r#1"],"void_by":"t2"}"#),
    ]);
    assert!(unreadable.is_empty());
    assert_eq!(settings.approval_required, Some(1_700_000_000_000));
    let waiver = Waiver {
        prs: ["o/r#1".to_string()].into(),
        void_by: Some("t2".into()),
    };
    assert_eq!(settings.approval_waived, Some(waiver));
    assert_eq!(TaskSettings::read([]).0, TaskSettings::default());
}

#[test]
fn an_unreadable_approval_of_a_task_counts_as_required() {
    for row in [("approval_required", "soon"), ("approval_waived", "{")] {
        let (settings, unreadable) = TaskSettings::read([row]);
        assert_eq!(settings.approval_required, Some(i64::MAX), "{row:?}");
        assert_eq!(settings.approval_waived, None);
        assert_eq!(unreadable, [row.0]);
    }
    // A readable time is kept beside a waiver that cannot be read.
    let rows = [("approval_waived", "{"), ("approval_required", "5")];
    assert_eq!(TaskSettings::read(rows).0.approval_required, Some(5));
    let (settings, unreadable) = TaskSettings::read([("memory", "lots")]);
    assert_eq!(settings, TaskSettings::default());
    assert_eq!(unreadable, ["memory"]);
}

#[test]
fn a_task_setting_is_written_as_setting_and_value() {
    let wire = json!({"setting": "approval", "value": "required"});
    let read: TaskSetting = serde_json::from_value(wire.clone()).unwrap();
    assert_eq!(read, TaskSetting::Approval(Required));
    assert_eq!((read.name(), &*read.value_text()), ("approval", "required"));
    assert_eq!(serde_json::to_value(read).unwrap(), wire);
}

/// FR-001: a setting without a coordinator level cannot even be named.
#[test]
fn a_setting_without_a_coordinator_level_cannot_be_parsed() {
    let parse = |value| serde_json::from_value::<CoordinatorSetting>(value);
    assert_eq!(
        parse(json!({"setting": "approval", "value": "not_required"})).unwrap(),
        CoordinatorSetting::Approval(NotRequired)
    );
    for setting in ["memory", "cpu", "no_checks_green"] {
        assert!(
            parse(json!({"setting": setting, "value": 1})).is_err(),
            "{setting}"
        );
    }
}

/// The wire form of a source is `{ level, id?, name? }` (contracts/client-api.md).
#[test]
fn a_source_is_written_as_level_id_and_name() {
    for (source, wire) in [
        (Source::Task, json!({"level": "task"})),
        (
            Source::LinkedTask {
                id: "t1".into(),
                title: "Fix it".into(),
            },
            json!({"level": "linked_task", "id": "t1", "name": "Fix it"}),
        ),
        (Source::Coordinator, json!({"level": "coordinator"})),
        (from_project(), json!({"level": "project", "id": PROJECT})),
        (Source::Installation, json!({"level": "installation"})),
    ] {
        assert_eq!(serde_json::to_value(&source).unwrap(), wire);
    }
}

/// The approval per task from its coordinator and project, and what a change of them reaches
/// (data-model.md, *Approval* and *Preview*).
mod approval {
    use std::collections::{BTreeMap, BTreeSet};

    use micold_core::coordination::board::Phase;
    use micold_core::coordination::settings::approval::{
        approvals, preview, ApprovalChange, ApprovalPreview, ApprovalTask, ApprovalValues,
        CoordinatorValues, ProjectValues,
    };
    use micold_core::coordination::settings::{Approval, Source};

    use Approval::{NotRequired, Required};

    /// Coordinators `(id, value, projects)` and registered projects `(identity, require_approval,
    /// no_checks_green)`.
    fn values(
        coordinators: &[(&str, Option<Approval>, &[&str])],
        projects: &[(&str, bool, bool)],
    ) -> ApprovalValues {
        ApprovalValues {
            coordinators: coordinators
                .iter()
                .map(|(id, approval, projects)| {
                    let values = CoordinatorValues {
                        approval: *approval,
                        projects: projects
                            .iter()
                            .map(|p| p.to_string())
                            .collect::<BTreeSet<_>>(),
                    };
                    (id.to_string(), values)
                })
                .collect::<BTreeMap<_, _>>(),
            projects: projects
                .iter()
                .map(|(identity, required, no_checks_green)| {
                    let values = ProjectValues {
                        required: *required,
                        no_checks_green: *no_checks_green,
                    };
                    (identity.to_string(), values)
                })
                .collect::<BTreeMap<_, _>>(),
        }
    }

    fn task(id: &str, coordinator: &str, project: &str, phase: Option<Phase>) -> ApprovalTask {
        ApprovalTask {
            id: id.into(),
            coordinator: coordinator.into(),
            project: project.into(),
            phase,
            title: format!("title of {id}"),
            ..ApprovalTask::default()
        }
    }

    const REVIEW: Option<Phase> = Some(Phase::ReviewShip);
    const PLAN: Option<Phase> = Some(Phase::Plan);

    fn names(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    fn of_project(identity: &str) -> Source {
        Source::Project {
            identity: identity.into(),
        }
    }

    /// The coordinator's value, else the registered project's, else "required" (R12). Ended tasks
    /// too, and one coordinator's value touches no task of another (SC-008).
    #[test]
    fn each_task_takes_its_coordinators_value_then_its_projects() {
        let values = values(
            &[("c1", Some(NotRequired), &["a"]), ("c2", None, &["a", "b"])],
            &[("a", true, false), ("b", false, false)],
        );
        let tasks = [
            task("own", "c1", "a", PLAN),
            task("project", "c2", "a", PLAN),
            task("off", "c2", "b", None),
            task("unregistered", "c2", "gone", PLAN),
        ];
        let found: Vec<_> = approvals(&tasks, &values)
            .in_force
            .into_iter()
            .map(|(id, held)| (id, held.value, held.source))
            .collect();
        let expected = [
            ("off", NotRequired, of_project("b")),
            ("own", NotRequired, Source::Coordinator),
            ("project", Required, of_project("a")),
            ("unregistered", Required, Source::Installation),
        ]
        .map(|(id, value, source)| (id.to_string(), value, source));
        assert_eq!(found, expected);
    }

    fn two_projects() -> (ApprovalValues, Vec<ApprovalTask>) {
        let values = values(
            &[("c1", None, &["a", "b"]), ("c2", None, &["a"])],
            &[("a", true, true), ("b", false, true), ("c", true, false)],
        );
        let tasks = vec![
            task("review", "c1", "a", REVIEW),
            task("plan", "c1", "a", PLAN),
            task("ended", "c1", "a", None),
            task("already", "c1", "b", REVIEW),
            task("other", "c2", "a", REVIEW),
        ];
        (values, tasks)
    }

    fn coordinator_change(value: Option<Approval>) -> ApprovalChange {
        ApprovalChange::Coordinator {
            coordinator: "c1".into(),
            value,
        }
    }

    /// The tasks are those in REVIEW/SHIP that would no longer need the approval; the projects all
    /// that the coordinator's value reaches, also one that already merges without approval.
    #[test]
    fn a_coordinator_switched_off_names_its_projects_and_its_tasks_in_review() {
        let (values, tasks) = two_projects();
        assert_eq!(
            preview(&coordinator_change(Some(NotRequired)), &tasks, &values),
            ApprovalPreview {
                projects: names(&["a", "b"]),
                tasks: names(&["review"]),
                no_checks_green: names(&["a", "b"]),
                needs_confirm: true,
                lift: false,
            }
        );
    }

    #[test]
    fn a_coordinator_that_loosens_nothing_needs_no_confirmation() {
        let (values, tasks) = two_projects();
        let seen = preview(&coordinator_change(Some(Required)), &tasks, &values);
        assert_eq!(seen.projects, names(&["a", "b"]));
        assert!(seen.tasks.is_empty());
        assert!(!seen.needs_confirm);
        // The value it already has changes nothing.
        assert_eq!(
            preview(&coordinator_change(None), &tasks, &values),
            ApprovalPreview::default()
        );
    }

    /// Without a task in any phase the project's merges would still go without approval.
    #[test]
    fn a_coordinator_switched_off_needs_confirmation_also_without_tasks() {
        let (values, _) = two_projects();
        let seen = preview(&coordinator_change(Some(NotRequired)), &[], &values);
        assert!(seen.tasks.is_empty());
        assert!(seen.needs_confirm);
    }

    /// Removing a "required" loosens where the project does not require it, also for the tasks of
    /// a project that the coordinator no longer selects.
    #[test]
    fn a_removed_required_needs_confirmation_where_the_project_needs_none() {
        let values = values(&[("c1", Some(Required), &[])], &[("b", false, false)]);
        let tasks = [task("t", "c1", "b", PLAN)];
        let seen = preview(&coordinator_change(None), &tasks, &values);
        assert_eq!(seen.projects, names(&["b"]));
        assert!(seen.tasks.is_empty());
        assert!(seen.needs_confirm);
    }

    fn selection(projects: &[&str]) -> ApprovalChange {
        ApprovalChange::Projects {
            coordinator: "c1".into(),
            projects: names(projects),
        }
    }

    /// FR-012: every added project of a coordinator set to "not required", whatever its own value.
    #[test]
    fn projects_added_to_a_coordinator_that_needs_none_are_named() {
        let values = values(
            &[("c1", Some(NotRequired), &["a"])],
            &[("a", true, false), ("b", false, true), ("c", true, false)],
        );
        assert_eq!(
            preview(&selection(&["a", "b", "c"]), &[], &values),
            ApprovalPreview {
                projects: names(&["b", "c"]),
                tasks: vec![],
                no_checks_green: names(&["b"]),
                needs_confirm: true,
                lift: false,
            }
        );
        // Removing loosens nothing.
        assert_eq!(
            preview(&selection(&[]), &[], &values),
            ApprovalPreview::default()
        );
    }

    #[test]
    fn projects_added_to_another_coordinator_need_no_confirmation() {
        let values = values(&[("c1", None, &["a"])], &[("b", false, false)]);
        let seen = preview(&selection(&["a", "b"]), &[], &values);
        assert_eq!(seen.projects, names(&["b"]));
        assert!(!seen.needs_confirm);
    }

    fn project_change(project: &str, required: bool) -> ApprovalChange {
        ApprovalChange::Project {
            project: project.into(),
            required,
        }
    }

    /// The tasks of every coordinator without a value of its own.
    #[test]
    fn a_project_switched_off_names_the_tasks_that_follow_it() {
        let (values, mut tasks) = two_projects();
        assert_eq!(
            preview(&project_change("a", false), &tasks, &values),
            ApprovalPreview {
                projects: names(&["a"]),
                tasks: names(&["other", "review"]),
                no_checks_green: names(&["a"]),
                needs_confirm: true,
                lift: false,
            }
        );
        // Only an open task in another phase: no name, still a confirmation.
        tasks.retain(|t| t.phase != REVIEW);
        let seen = preview(&project_change("a", false), &tasks, &values);
        assert!(seen.tasks.is_empty());
        assert!(seen.needs_confirm);
        // An ended task is reached by nothing.
        tasks.retain(|t| t.phase.is_none());
        assert!(!preview(&project_change("a", false), &tasks, &values).needs_confirm);
    }

    #[test]
    fn a_project_change_reaches_nothing_when_nothing_changes() {
        let (values, tasks) = two_projects();
        for change in [project_change("a", true), project_change("gone", false)] {
            assert_eq!(
                preview(&change, &tasks, &values),
                ApprovalPreview::default(),
                "{change:?}"
            );
        }
    }

    /// Linked tasks, a task's own override and what a lift reaches (data-model.md, *Approval*,
    /// *Changes* and *Preview*; FR-038).
    mod linked {
        use std::collections::BTreeSet;

        use micold_core::coordination::settings::approval::{
            apply, approvals, preview, settle, shown, ApprovalChange, ApprovalPreview,
            ApprovalTask, ApprovalValues, Waiver,
        };
        use micold_core::coordination::settings::{Approval, InForce, Source};

        use super::{names, of_project, values, PLAN, REVIEW};
        use Approval::{NotRequired, Required};

        /// `c1` merges without approval, `c2` follows the project, which needs none, and `c3`
        /// needs it.
        fn off() -> ApprovalValues {
            values(
                &[
                    ("c1", Some(NotRequired), &["a", "b"]),
                    ("c2", None, &["a"]),
                    ("c3", Some(Required), &["a"]),
                ],
                &[("a", false, false), ("b", false, false)],
            )
        }

        /// An open task of `c1` in project `a`, queued at `created`.
        fn task(id: &str, created: i64) -> ApprovalTask {
            ApprovalTask {
                created_at: created,
                ..super::task(id, "c1", "a", PLAN)
            }
        }

        fn prs(keys: &[&str]) -> BTreeSet<String> {
            keys.iter().map(|k| k.to_string()).collect()
        }

        trait With {
            fn of(self, coordinator: &str) -> Self;
            fn issue(self, number: u64) -> Self;
            fn prs(self, keys: &[&str]) -> Self;
            fn required(self, at: i64) -> Self;
            fn waived(self, keys: &[&str]) -> Self;
            fn ended(self) -> Self;
            fn in_review(self) -> Self;
        }

        impl With for ApprovalTask {
            fn of(mut self, coordinator: &str) -> Self {
                self.coordinator = coordinator.into();
                self
            }
            fn issue(mut self, number: u64) -> Self {
                self.issue = Some(("o/r".into(), number));
                self
            }
            fn prs(mut self, keys: &[&str]) -> Self {
                self.prs = prs(keys);
                self
            }
            fn required(mut self, at: i64) -> Self {
                self.required = Some(at);
                self
            }
            fn waived(mut self, keys: &[&str]) -> Self {
                self.waived = Some(Waiver {
                    prs: prs(keys),
                    void_by: None,
                });
                self
            }
            fn ended(mut self) -> Self {
                self.phase = None;
                self
            }
            fn in_review(mut self) -> Self {
                self.phase = REVIEW;
                self
            }
        }

        fn linked_to(id: &str) -> Source {
            Source::LinkedTask {
                id: id.into(),
                title: format!("title of {id}"),
            }
        }

        fn held(value: Approval, source: Source) -> InForce<Approval> {
            InForce { value, source }
        }

        fn in_force(tasks: &[ApprovalTask], id: &str) -> InForce<Approval> {
            approvals(tasks, &off()).in_force[id].clone()
        }

        fn change(task: &str, value: Option<Approval>) -> ApprovalChange {
            ApprovalChange::Task {
                task: task.into(),
                value,
            }
        }

        /// The ids of the tasks that the choice changed.
        fn choose(tasks: &mut [ApprovalTask], id: &str, value: Option<Approval>) -> Vec<String> {
            let done = apply(tasks, &off(), id, value, 1000);
            done.changed.into_iter().collect()
        }

        fn voided(pairs: &[(&str, &str)]) -> std::collections::BTreeMap<String, String> {
            pairs
                .iter()
                .map(|(task, by)| (task.to_string(), by.to_string()))
                .collect()
        }

        #[test]
        fn tasks_of_one_project_are_linked_by_issue_or_pull_request_transitively() {
            let mut elsewhere = task("elsewhere", 5).issue(7);
            elsewhere.project = "b".into();
            let mut other_repository = task("repository", 6);
            other_repository.issue = Some(("o/other".into(), 7));
            let tasks = [
                task("a", 1).issue(7).required(10),
                task("b", 2).issue(7).prs(&["o/r#1"]),
                task("c", 3).prs(&["o/r#1", "o/r#2"]),
                task("d", 4).prs(&["o/r#2"]),
                elsewhere,
                other_repository,
                task("alone", 7).issue(8),
            ];
            for id in ["b", "c", "d"] {
                assert_eq!(in_force(&tasks, id), held(Required, linked_to("a")), "{id}");
            }
            let own = held(NotRequired, Source::Coordinator);
            for id in ["elsewhere", "repository", "alone"] {
                assert_eq!(in_force(&tasks, id), own, "{id}");
            }
            assert_eq!(in_force(&tasks, "a"), held(Required, Source::Task));
        }

        #[test]
        fn the_source_is_the_earliest_required_then_the_smallest_id() {
            let tasks = [
                task("c", 1).issue(7).required(20),
                task("b", 2).issue(7).required(10),
                task("a", 3).issue(7).required(10),
                task("d", 4).issue(7),
            ];
            assert_eq!(in_force(&tasks, "d"), held(Required, linked_to("a")));
            assert_eq!(in_force(&tasks, "a"), held(Required, Source::Task));
            // Its own "required" is later: the source is still the earliest.
            assert_eq!(in_force(&tasks, "c"), held(Required, linked_to("a")));
        }

        /// US3 6 and 7: the second task for the issue needs it too, whether the first one is
        /// queued, cancelled or done.
        #[test]
        fn a_new_task_for_the_issue_needs_the_approval_whatever_became_of_the_first() {
            for first in [task("first", 1), task("first", 1).ended()] {
                let tasks = [first.issue(7).required(10), task("second", 2).issue(7)];
                let expected = held(Required, linked_to("first"));
                assert_eq!(in_force(&tasks, "second"), expected);
            }
        }

        /// US3 8: the link goes over a pull request to a task that names no issue.
        #[test]
        fn a_task_that_reports_the_pull_request_of_a_linked_one_needs_the_approval() {
            let tasks = [
                task("a", 1).issue(7).required(10).ended(),
                task("b", 2).issue(7).prs(&["o/r#1"]),
                task("c", 3).prs(&["o/r#1"]),
            ];
            assert_eq!(in_force(&tasks, "c"), held(Required, linked_to("a")));
        }

        /// US3 9: "not required" holds for its own task only, also where "required" was set.
        #[test]
        fn not_required_holds_for_its_own_task_only() {
            let mut tasks = vec![
                task("a", 1).issue(7).required(10).prs(&["o/r#1"]),
                task("b", 2).issue(7),
            ];
            assert_eq!(choose(&mut tasks, "a", Some(NotRequired)), ["a"]);
            assert_eq!(in_force(&tasks, "a"), held(NotRequired, Source::Task));
            assert_eq!(in_force(&tasks, "b"), held(Required, linked_to("a")));
            assert_eq!(tasks[0].required, Some(10), "required stays where it is");
            let waiver = tasks[0].waived.clone().unwrap();
            assert_eq!((waiver.prs, waiver.void_by), (prs(&["o/r#1"]), None));
        }

        /// US3 10 and FR-014: the lift names every open task that would no longer need the
        /// approval, in any phase, and removes "required" also where the task has ended.
        #[test]
        fn default_at_a_linked_task_lifts_the_required_of_all() {
            let mut tasks = vec![
                task("a", 1).issue(7).required(10).ended(),
                task("b", 2).issue(7),
                task("c", 3).issue(7).in_review(),
                task("kept", 4).issue(7).of("c3"),
                task("waived", 5).issue(7).waived(&[]),
            ];
            let seen = shown(&tasks, &off());
            for id in ["b", "c", "kept"] {
                assert_eq!(seen[id].choice, Some(Required), "{id}");
            }
            assert_eq!(
                preview(&change("b", None), &tasks, &off()),
                ApprovalPreview {
                    projects: names(&["a"]),
                    tasks: names(&["b", "c"]),
                    no_checks_green: vec![],
                    needs_confirm: true,
                    lift: true,
                }
            );
            let done = apply(&mut tasks, &off(), "b", None, 1000);
            assert!(done.lift);
            assert_eq!(done.changed.into_iter().collect::<Vec<_>>(), ["a"]);
            assert!(tasks.iter().all(|t| t.required.is_none()));
            assert!(tasks[4].waived.is_some(), "a waiver that is not void stays");
            let own = held(NotRequired, Source::Coordinator);
            assert_eq!(in_force(&tasks, "b"), own);
            let kept = held(Required, Source::Coordinator);
            assert_eq!(in_force(&tasks, "kept"), kept);
        }

        #[test]
        fn a_lift_is_confirmed_also_when_no_value_changes() {
            let tasks = [task("a", 1).issue(7).required(10).of("c3")];
            let seen = preview(&change("a", None), &tasks, &off());
            assert!(seen.lift && seen.needs_confirm);
            assert!(seen.tasks.is_empty());
        }

        /// Edge: an ended "required" is lifted at an open task with "not required" by setting
        /// that one to "default" first.
        #[test]
        fn at_a_task_with_not_required_the_lift_takes_two_choices() {
            let mut tasks = vec![
                task("done", 1).issue(7).required(10).ended(),
                task("open", 2).issue(7).waived(&[]),
            ];
            let seen = shown(&tasks, &off());
            assert_eq!(seen["open"].choice, Some(NotRequired));
            assert_eq!(seen["open"].default, held(Required, linked_to("done")));
            assert_eq!(choose(&mut tasks, "open", None), ["open"]);
            assert_eq!(shown(&tasks, &off())["open"].choice, Some(Required));
            assert_eq!(choose(&mut tasks, "open", None), ["done"]);
            let own = held(NotRequired, Source::Coordinator);
            assert_eq!(in_force(&tasks, "open"), own);
        }

        #[test]
        fn the_choice_shown_and_what_default_stands_for() {
            let tasks = [
                task("set", 1).issue(7).required(10),
                task("linked", 2).issue(7),
                task("waived", 3).issue(7).waived(&[]),
                task("plain", 4),
                task("alone", 5).required(20),
            ];
            let seen = shown(&tasks, &off());
            let own = held(NotRequired, Source::Coordinator);
            for (id, choice, default) in [
                ("set", Some(Required), own.clone()),
                ("linked", Some(Required), own.clone()),
                (
                    "waived",
                    Some(NotRequired),
                    held(Required, linked_to("set")),
                ),
                ("plain", None, own.clone()),
                ("alone", Some(Required), own.clone()),
            ] {
                let found = (seen[id].choice, &seen[id].default);
                assert_eq!(found, (choice, &default), "{id}");
            }
        }

        /// *Changes*: a request for the choice that is shown changes nothing.
        #[test]
        fn a_request_for_the_choice_that_is_shown_changes_nothing() {
            let before = vec![
                task("set", 1).issue(7).required(10),
                task("linked", 2).issue(7),
                task("waived", 3).waived(&[]).prs(&["o/r#1"]),
                task("plain", 4),
            ];
            for (id, value) in [
                ("linked", Some(Required)),
                ("set", Some(Required)),
                ("waived", Some(NotRequired)),
                ("plain", None),
            ] {
                let mut tasks = before.clone();
                assert!(choose(&mut tasks, id, value).is_empty(), "{id}");
                assert_eq!(tasks, before, "{id}");
                let seen = preview(&change(id, value), &tasks, &off());
                assert_eq!(seen, ApprovalPreview::default(), "{id}");
            }
        }

        #[test]
        fn required_is_stored_with_its_time_and_removes_the_waiver() {
            let mut tasks = vec![task("plain", 1), task("waived", 2).required(10).waived(&[])];
            assert_eq!(choose(&mut tasks, "plain", Some(Required)), ["plain"]);
            assert_eq!(tasks[0].required, Some(1000));
            assert_eq!(choose(&mut tasks, "waived", Some(Required)), ["waived"]);
            let kept = (tasks[1].required, &tasks[1].waived);
            assert_eq!(kept, (Some(10), &None));
        }

        #[test]
        fn not_required_for_an_open_task_is_confirmed_and_names_it_in_review() {
            let tasks = [task("r", 1).of("c3").in_review(), task("p", 2).of("c3")];
            let seen = preview(&change("r", Some(NotRequired)), &tasks, &off());
            assert_eq!((seen.tasks, seen.needs_confirm), (names(&["r"]), true));
            let seen = preview(&change("p", Some(NotRequired)), &tasks, &off());
            assert_eq!((seen.tasks, seen.needs_confirm), (vec![], true));
            assert!(!seen.lift);
        }

        /// The first edge of a stale "not required": the late pull request is shared with a task
        /// of a "required", which stays the source.
        #[test]
        fn a_late_pull_request_of_a_linked_required_voids_the_waiver() {
            let tasks = [
                task("a", 1).issue(7).required(10).prs(&["o/r#2"]),
                task("t", 2)
                    .issue(7)
                    .prs(&["o/r#1", "o/r#2"])
                    .waived(&["o/r#1"]),
            ];
            let found = approvals(&tasks, &off());
            assert_eq!(found.in_force["t"], held(Required, linked_to("a")));
            assert_eq!(found.voided, voided(&[("t", "a")]));
            assert_eq!(shown(&tasks, &off())["t"].choice, Some(Required));
        }

        /// The second: the other task needs the approval only through its coordinator. It is the
        /// source; "not required" again is a change, and "default" a lift after which the task
        /// follows its own coordinator.
        #[test]
        fn a_waiver_voided_by_another_coordinators_value_can_be_set_again_or_lifted() {
            let stale = vec![
                task("other", 1).of("c3").prs(&["o/r#1"]),
                task("t", 2).prs(&["o/r#1"]).waived(&[]).in_review(),
            ];
            assert_eq!(in_force(&stale, "t"), held(Required, linked_to("other")));

            let mut tasks = stale.clone();
            let seen = preview(&change("t", Some(NotRequired)), &tasks, &off());
            assert_eq!((seen.tasks, seen.needs_confirm), (names(&["t"]), true));
            assert_eq!(choose(&mut tasks, "t", Some(NotRequired)), ["t"]);
            assert_eq!(in_force(&tasks, "t"), held(NotRequired, Source::Task));
            assert!(approvals(&tasks, &off()).voided.is_empty());

            let mut tasks = stale;
            let seen = preview(&change("t", None), &tasks, &off());
            assert!(seen.lift && seen.needs_confirm);
            assert_eq!(seen.tasks, names(&["t"]));
            let done = apply(&mut tasks, &off(), "t", None, 1000);
            assert_eq!(done.voided, voided(&[("t", "other")]));
            assert_eq!(done.changed.into_iter().collect::<Vec<_>>(), ["t"]);
            let own = held(NotRequired, Source::Coordinator);
            assert_eq!(in_force(&tasks, "t"), own);
        }

        /// R5: once void it stays so, also when the other task no longer needs the approval.
        #[test]
        fn a_void_waiver_stays_void_after_the_other_task_is_waived() {
            let mut tasks = vec![
                task("a", 1).required(10).prs(&["o/r#1"]),
                task("t", 2).prs(&["o/r#1"]).waived(&[]),
            ];
            assert_eq!(settle(&mut tasks, &off()), voided(&[("t", "a")]));
            assert!(settle(&mut tasks, &off()).is_empty(), "already marked");
            choose(&mut tasks, "a", Some(NotRequired));
            assert_eq!(in_force(&tasks, "t"), held(Required, linked_to("a")));

            // Without the mark stored first, the choice itself stores it.
            let mut tasks = vec![
                task("a", 1).of("c3").prs(&["o/r#1"]),
                task("t", 2).prs(&["o/r#1"]).waived(&[]),
            ];
            let done = apply(&mut tasks, &off(), "a", Some(NotRequired), 1000);
            assert_eq!(done.voided, voided(&[("t", "a")]));
            assert_eq!(in_force(&tasks, "t"), held(Required, linked_to("a")));
        }

        /// R5: two waived tasks that share a late pull request do not make each other need the
        /// approval, but a chain from a task that needs it reaches both.
        #[test]
        fn void_waivers_are_the_least_fixed_point() {
            let mut tasks = vec![
                task("x", 1).prs(&["o/r#1"]).waived(&[]),
                task("y", 2).prs(&["o/r#1", "o/r#2"]).waived(&[]),
            ];
            assert!(approvals(&tasks, &off()).voided.is_empty());
            tasks.push(task("needs", 3).of("c3").prs(&["o/r#2"]));
            let found = approvals(&tasks, &off()).voided;
            assert_eq!(found, voided(&[("x", "y"), ("y", "needs")]));
        }

        /// *Preview*: a task with a value of its own is not reached by a change below it.
        #[test]
        fn a_change_below_the_task_reaches_no_task_that_overrides_it() {
            let mut required = off();
            required.projects.get_mut("a").unwrap().required = true;
            let tasks = [
                task("set", 1).of("c2").required(10).in_review(),
                task("plain", 2).of("c2").in_review(),
            ];
            let asked = ApprovalChange::Project {
                project: "a".into(),
                required: false,
            };
            let seen = preview(&asked, &tasks, &required);
            assert_eq!(seen.tasks, names(&["plain"]));
            let plain = held(NotRequired, of_project("a"));
            assert_eq!(in_force(&tasks, "plain"), plain);
        }

        /// A repeatable source of pseudo-random numbers (xorshift64).
        struct Random(u64);

        impl Random {
            fn below(&mut self, n: u64) -> u64 {
                self.0 ^= self.0 << 13;
                self.0 ^= self.0 >> 7;
                self.0 ^= self.0 << 17;
                self.0 % n
            }

            fn one_in(&mut self, n: u64) -> bool {
                self.below(n) == 0
            }

            fn keys(&mut self) -> BTreeSet<String> {
                (0..4)
                    .filter(|_| self.one_in(4))
                    .map(|n| format!("o/r#{n}"))
                    .collect()
            }

            fn tasks(&mut self) -> Vec<ApprovalTask> {
                (0..2 + self.below(7))
                    .map(|n| {
                        let coordinator = ["c1", "c2", "c3"][self.below(3) as usize];
                        let mut t = task(&format!("t{n}"), self.below(4) as i64).of(coordinator);
                        t.phase = [PLAN, REVIEW, None][self.below(3) as usize];
                        t.project = ["a", "a", "b"][self.below(3) as usize].into();
                        t.issue = self.one_in(2).then(|| ("o/r".into(), self.below(3)));
                        t.prs = self.keys();
                        t.required = self.one_in(4).then(|| self.below(4) as i64);
                        t.waived = self.one_in(3).then(|| Waiver {
                            prs: self.keys(),
                            void_by: self.one_in(5).then(|| "t0".into()),
                        });
                        t
                    })
                    .collect()
            }
        }

        /// The places of the tasks linked to `id`, found the slow way.
        fn group(tasks: &[ApprovalTask], id: &str) -> Vec<usize> {
            let mut found = vec![tasks.iter().position(|t| t.id == id).unwrap()];
            let mut next = 0;
            while next < found.len() {
                let a = &tasks[found[next]];
                for (i, b) in tasks.iter().enumerate() {
                    let same_issue = a.issue.is_some() && a.issue == b.issue;
                    let linked =
                        a.project == b.project && (same_issue || !a.prs.is_disjoint(&b.prs));
                    if linked && !found.contains(&i) {
                        found.push(i);
                    }
                }
                next += 1;
            }
            found
        }

        #[test]
        fn over_many_task_sets() {
            let mut random = Random(0x3247);
            let (mut lifts, mut voids, mut reached) = (0, 0, 0);
            let values = off();
            for round in 0..3000 {
                let tasks = random.tasks();
                let found = approvals(&tasks, &values);
                voids += found.voided.len();

                // The order of the tasks does not matter.
                let mut shuffled = tasks.clone();
                for i in (1..shuffled.len()).rev() {
                    shuffled.swap(i, random.below(i as u64 + 1) as usize);
                }
                assert_eq!(approvals(&shuffled, &values), found, "round {round}");
                let seen = shown(&tasks, &values);
                assert_eq!(shown(&shuffled, &values), seen, "round {round}");

                // A lift leaves no "required" in the group, and names what it loosens.
                if let Some(t) = tasks.iter().find(|t| seen[&t.id].choice == Some(Required)) {
                    lifts += 1;
                    let named = preview(&change(&t.id, None), &tasks, &values);
                    let mut after = tasks.clone();
                    let done = apply(&mut after, &values, &t.id, None, 1000);
                    assert!(done.lift, "round {round}");
                    let now = approvals(&after, &values);
                    assert!(now.voided.is_empty(), "round {round}");
                    let seen_after = shown(&after, &values);
                    for i in group(&after, &t.id) {
                        assert_eq!(after[i].required, None, "round {round}");
                        let choice = seen_after[&after[i].id].choice;
                        assert_ne!(choice, Some(Required), "round {round}");
                    }
                    let loosened: BTreeSet<String> = after
                        .iter()
                        .filter(|t| {
                            t.phase.is_some()
                                && found.in_force[&t.id].value == Required
                                && now.in_force[&t.id].value == NotRequired
                        })
                        .map(|t| t.id.clone())
                        .collect();
                    let loosened: Vec<String> = loosened.into_iter().collect();
                    assert_eq!(named.tasks, loosened, "round {round}");
                }

                // SC-008: a coordinator's value changes a task of another one only by making its
                // waiver void (FR-038).
                let mut changed = values.clone();
                changed.coordinators.get_mut("c1").unwrap().approval =
                    [None, Some(Required)][random.below(2) as usize];
                let now = approvals(&tasks, &changed);
                for t in tasks.iter().filter(|t| t.coordinator != "c1") {
                    if found.in_force[&t.id] != now.in_force[&t.id] {
                        reached += 1;
                        assert!(t.waived.is_some(), "round {round}: {t:?}");
                        let marks = (found.voided.get(&t.id), now.voided.get(&t.id));
                        assert_ne!(marks.0, marks.1, "round {round}: {t:?}");
                    }
                }
            }
            // The cases occur at all.
            let counts = (lifts, voids, reached);
            assert!(lifts > 100 && voids > 100 && reached > 0, "{counts:?}");
        }
    }
}

/// The requests, replies and rows of the settings (contracts/client-api.md).
mod api {
    use micold_core::coordination::settings::{Approval, CoordinatorSetting, Source, TaskSetting};
    use micold_core::platform::client_api::classify::{classify, Access};
    use micold_core::platform::client_api::messages::{
        ApprovalChange, ApprovalConfirmation, ApprovalPreview, ClientRequest, CoordinatorRow,
        CoordinatorSettingChange, OverriddenBy, RequestBody, ServerBody, SettingCoordinator,
        SettingInForce, TaskSettingChange, TaskSettingRow, TaskSettingsRow,
    };
    use serde_json::{json, Value};

    fn request(body: Value) -> ClientRequest {
        let text = body.to_string();
        serde_json::from_str(&text).unwrap_or_else(|e| panic!("{text}: {e}"))
    }

    fn set_approval(
        value: Option<&str>,
    ) -> (CoordinatorSettingChange, Option<ApprovalConfirmation>) {
        let mut body = json!({"id": 1, "type": "set_coordinator_setting", "coordinator": "c1",
            "setting": "approval"});
        if let Some(value) = value {
            body["value"] = value.into();
            body["confirm"] = json!({"projects": ["a"]});
        }
        match request(body).body {
            RequestBody::SetCoordinatorSetting {
                coordinator,
                change,
                confirm,
            } => {
                assert_eq!(coordinator, "c1");
                (change, confirm)
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn a_coordinator_value_is_set_and_removed() {
        let (change, confirm) = set_approval(Some("not_required"));
        assert_eq!(
            change.value(),
            Ok(Some(CoordinatorSetting::Approval(Approval::NotRequired)))
        );
        assert_eq!(change.name(), "approval");
        assert_eq!(confirm.unwrap().projects, ["a"]);

        let (change, confirm) = set_approval(None);
        assert_eq!(change.value(), Ok(None));
        assert_eq!(confirm, None);
    }

    /// FR-005: refused with the choices, so the value must reach the handler. FR-001: a setting
    /// without the level does not.
    #[test]
    fn another_choice_is_answered_with_the_choices_and_another_setting_is_not_a_request() {
        let (change, _) = set_approval(Some("maybe"));
        assert_eq!(change.value(), Err(vec!["required", "not_required"]));

        let memory = json!({"id": 1, "type": "set_coordinator_setting", "coordinator": "c1",
            "setting": "memory", "value": "1Gi"});
        assert!(serde_json::from_value::<ClientRequest>(memory).is_err());
    }

    #[test]
    fn a_preview_names_the_change() {
        for (change, expected) in [
            (
                json!({"kind": "coordinator", "coordinator": "c1", "value": "not_required"}),
                ApprovalChange::Coordinator {
                    coordinator: "c1".into(),
                    value: Some(Approval::NotRequired),
                },
            ),
            (
                json!({"kind": "coordinator", "coordinator": "c1"}),
                ApprovalChange::Coordinator {
                    coordinator: "c1".into(),
                    value: None,
                },
            ),
            (
                json!({"kind": "projects", "coordinator": "c1", "projects": ["a"]}),
                ApprovalChange::Projects {
                    coordinator: "c1".into(),
                    projects: vec!["a".into()],
                },
            ),
            (
                json!({"kind": "task", "task": "t", "value": "required"}),
                ApprovalChange::Task {
                    task: "t".into(),
                    value: Some(Approval::Required),
                },
            ),
            (
                json!({"kind": "task", "task": "t"}),
                ApprovalChange::Task {
                    task: "t".into(),
                    value: None,
                },
            ),
            (
                json!({"kind": "project", "project": "a", "required": false}),
                ApprovalChange::Project {
                    project: "a".into(),
                    required: false,
                },
            ),
        ] {
            let body = request(json!({"id": 1, "type": "preview_approval", "change": change})).body;
            assert_eq!(body, RequestBody::PreviewApproval { change: expected });
        }
    }

    fn task_setter(body: Value) -> (TaskSettingChange, Option<ApprovalConfirmation>) {
        match request(body).body {
            RequestBody::SetTaskSetting {
                task,
                change,
                confirm,
            } => {
                assert_eq!(task, "t");
                (change, confirm)
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn a_task_choice_is_set_and_removed_with_the_tasks_confirmed() {
        let body = json!({"id": 1, "type": "set_task_setting", "task": "t", "setting": "approval",
            "value": "not_required", "confirm": {"projects": ["a"], "tasks": ["t"]}});
        let set = request(body.clone());
        assert_eq!(classify(&set), Access::Write);
        assert_eq!(set.body.daemon(), None);
        let (change, confirm) = task_setter(body);
        assert_eq!(
            change.value(),
            Ok(Some(TaskSetting::Approval(Approval::NotRequired)))
        );
        assert_eq!(change.name(), "approval");
        assert_eq!(confirm.unwrap().tasks, ["t"]);

        let removed = json!({"id": 1, "type": "set_task_setting", "task": "t",
            "setting": "approval"});
        let (change, confirm) = task_setter(removed);
        assert_eq!((change.value(), confirm), (Ok(None), None));

        let other = json!({"id": 1, "type": "set_task_setting", "task": "t",
            "setting": "approval", "value": "maybe"});
        let choices = Err(vec!["required", "not_required"]);
        assert_eq!(task_setter(other).0.value(), choices);
        let memory = json!({"id": 1, "type": "set_task_setting", "task": "t",
            "setting": "memory", "value": "1Gi"});
        assert!(serde_json::from_value::<ClientRequest>(memory).is_err());
    }

    #[test]
    fn a_selection_carries_the_confirmation_and_an_older_client_none() {
        let mut body = json!({"id": 1, "type": "set_coordinator_projects", "coordinator": "c1",
            "projects": ["a"]});
        let older = request(body.clone()).body;
        assert!(matches!(
            older,
            RequestBody::SetCoordinatorProjects { confirm: None, .. }
        ));
        body["confirm"] = json!({"projects": ["a"], "tasks": []});
        assert!(matches!(
            request(body).body,
            RequestBody::SetCoordinatorProjects {
                confirm: Some(_),
                ..
            }
        ));
    }

    /// Setting is an operator's write (the approval's owner check is the handler's); the preview
    /// is the owner's.
    #[test]
    fn the_setter_is_a_write_and_the_preview_is_the_owners() {
        let set = request(
            json!({"id": 1, "type": "set_coordinator_setting", "coordinator": "c1",
            "setting": "approval"}),
        );
        assert_eq!(classify(&set), Access::Write);
        let preview = request(json!({"id": 1, "type": "preview_approval",
            "change": {"kind": "project", "project": "a", "required": true}}));
        assert_eq!(classify(&preview), Access::SettingsWrite);
        assert_eq!(set.body.daemon(), None);
        assert_eq!(preview.body.daemon(), None);
    }

    #[test]
    fn a_refusal_carries_what_the_client_shows_next() {
        let preview = ApprovalPreview {
            projects: vec!["a".into()],
            tasks: vec!["t".into()],
            no_checks_green: vec![],
            needs_confirm: true,
            lift: false,
        };
        assert_eq!(
            serde_json::to_value(ServerBody::ConfirmationOutdated { preview }).unwrap(),
            json!({"type": "confirmation_outdated", "preview": {"projects": ["a"], "tasks": ["t"],
                "no_checks_green": [], "needs_confirm": true}})
        );
        let refused = ServerBody::InvalidSetting {
            setting: "approval".into(),
            choices: vec!["required".into()],
        };
        assert_eq!(
            serde_json::to_value(refused).unwrap(),
            json!({"type": "invalid_setting", "setting": "approval", "choices": ["required"]})
        );
    }

    #[test]
    fn the_rows_say_the_value_and_its_source() {
        let mut task = TaskSettingsRow {
            approval: TaskSettingRow {
                choice: None,
                in_force: Approval::Required,
                source: Source::Coordinator,
                default: SettingInForce {
                    in_force: Approval::Required,
                    source: Source::Coordinator,
                },
            },
            max_ci_bounces: None,
        };
        let coordinator = json!({"in_force": "required", "source": {"level": "coordinator"}});
        assert_eq!(
            serde_json::to_value(&task).unwrap(),
            json!({"approval": {"in_force": "required", "source": {"level": "coordinator"},
                "default": coordinator}})
        );
        task.approval.choice = Some(Approval::NotRequired);
        task.approval.in_force = Approval::NotRequired;
        task.approval.source = Source::Task;
        assert_eq!(
            serde_json::to_value(task).unwrap(),
            json!({"approval": {"choice": "not_required", "in_force": "not_required",
                "source": {"level": "task"}, "default": coordinator}})
        );

        let overridden = OverriddenBy {
            approval: vec![SettingCoordinator {
                id: "c1".into(),
                name: "api".into(),
            }],
            ..OverriddenBy::default()
        };
        assert_eq!(
            serde_json::to_value(overridden).unwrap(),
            json!({"approval": [{"id": "c1", "name": "api"}]})
        );

        let wire = json!({"id": "c1", "name": "api", "projects": ["a"], "choices": {"model": null,
            "effort": null, "worker_model": null, "worker_effort": null}, "auto_fix": true,
            "settings": {
                "approval": {"value": "not_required", "projects": [{"project": "a",
                    "in_force": "not_required", "source": {"level": "coordinator"}}]},
                "auto_fix": {"projects": [{"project": "a", "in_force": true,
                    "source": {"level": "installation"}}]},
                "max_ci_bounces": {"value": 4, "projects": []},
                "auto_start": {"projects": []},
                "max_waiting_in_plan": {"projects": []},
                "review_reminder_hours": {"projects": []}}});
        let row: CoordinatorRow = serde_json::from_value(wire.clone()).unwrap();
        assert_eq!(serde_json::to_value(row).unwrap(), wire);
    }
}

/// US5: the pace per coordinator, the limit of failed attempts also per task.
mod pace {
    use std::collections::BTreeSet;

    use micold_core::coordination::board::{
        settle, BlockCause, Board, Item, ItemState, MoveCause, Open, Phase, ReviewClock, Slot, Want,
    };
    use micold_core::coordination::kanban::{KanbanOverride, Pace};
    use micold_core::coordination::settings::{
        CoordinatorSetting, CoordinatorSettings, InForce, PaceInForce, Source, TaskSetting,
        TaskSettings,
    };
    use serde_json::json;

    use super::{from_project, PROJECT};

    fn held<T>(value: T, source: Source) -> InForce<T> {
        InForce { value, source }
    }

    fn project(rules: serde_json::Value) -> KanbanOverride {
        serde_json::from_value(json!({ "rules": rules })).unwrap()
    }

    fn installation() -> Pace {
        Pace {
            max_ci_bounces: 4,
            review_reminder_hours: 48,
            auto_start: false,
            max_waiting_in_plan: 2,
        }
    }

    fn own() -> CoordinatorSettings {
        CoordinatorSettings {
            max_ci_bounces: Some(7),
            auto_start: Some(false),
            max_waiting_in_plan: Some(9),
            review_reminder_hours: Some(5),
            ..CoordinatorSettings::default()
        }
    }

    fn set_by_project() -> KanbanOverride {
        project(
            json!({"max_ci_bounces": 6, "auto_start": true, "max_waiting_in_plan": 3,
            "review_reminder_hours": 12}),
        )
    }

    /// FR-002: the coordinator's value, else the project's with its identity, else the
    /// installation's, for each of the four on its own.
    #[test]
    fn each_value_takes_the_first_level_that_is_present() {
        let got = own().pace(PROJECT, Some(&set_by_project()), &installation());
        assert_eq!(got.max_ci_bounces, held(7, Source::Coordinator));
        assert_eq!(got.auto_start, held(false, Source::Coordinator));
        assert_eq!(got.max_waiting_in_plan, held(9, Source::Coordinator));
        assert_eq!(got.review_reminder_hours, held(5, Source::Coordinator));

        let none = CoordinatorSettings::default();
        let got = none.pace(PROJECT, Some(&set_by_project()), &installation());
        assert_eq!(got.max_ci_bounces, held(6, from_project()));
        assert_eq!(got.auto_start, held(true, from_project()));
        assert_eq!(got.max_waiting_in_plan, held(3, from_project()));
        assert_eq!(got.review_reminder_hours, held(12, from_project()));

        for project_values in [None, Some(project(json!({})))] {
            let got = none.pace(PROJECT, project_values.as_ref(), &installation());
            assert_eq!(got.max_ci_bounces, held(4, Source::Installation));
            assert_eq!(got.auto_start, held(false, Source::Installation));
            assert_eq!(got.max_waiting_in_plan, held(2, Source::Installation));
            assert_eq!(got.review_reminder_hours, held(48, Source::Installation));
            assert_eq!(got.values(), installation());
        }
    }

    #[test]
    fn a_task_overrides_only_the_limit_of_failed_attempts() {
        let coordinators = own().pace(PROJECT, None, &installation());
        let task = TaskSettings {
            max_ci_bounces: Some(2),
            ..TaskSettings::default()
        };
        assert_eq!(
            coordinators.clone().with_task(&task),
            PaceInForce {
                max_ci_bounces: held(2, Source::Task),
                ..coordinators.clone()
            }
        );
        assert_eq!(
            coordinators.clone().with_task(&TaskSettings::default()),
            coordinators
        );
    }

    const RANGES: [(&str, u32, u32); 3] = [
        ("max_ci_bounces", 1, 20),
        ("max_waiting_in_plan", 1, 100),
        ("review_reminder_hours", 1, 720),
    ];

    fn read_number(settings: &CoordinatorSettings, name: &str) -> Option<u32> {
        match name {
            "max_ci_bounces" => settings.max_ci_bounces,
            "max_waiting_in_plan" => settings.max_waiting_in_plan,
            _ => settings.review_reminder_hours,
        }
    }

    #[test]
    fn stored_rows_give_a_coordinators_pace_within_its_ranges() {
        for (name, low, high) in RANGES {
            for value in [low, high] {
                let text = value.to_string();
                let (settings, unreadable) =
                    CoordinatorSettings::read([(name, text.as_str())], true);
                assert_eq!(read_number(&settings, name), Some(value), "{name}={text}");
                assert!(unreadable.is_empty(), "{name}={text}");
            }
            for text in [(low - 1).to_string(), (high + 1).to_string(), "many".into()] {
                let (settings, unreadable) =
                    CoordinatorSettings::read([(name, text.as_str())], true);
                assert_eq!(settings, CoordinatorSettings::default(), "{name}={text}");
                assert_eq!(unreadable, [name], "{name}={text}");
            }
        }
        for (text, value) in [("on", true), ("off", false)] {
            let (settings, unreadable) = CoordinatorSettings::read([("auto_start", text)], true);
            assert_eq!(settings.auto_start, Some(value));
            assert!(unreadable.is_empty());
        }
        let (settings, unreadable) = CoordinatorSettings::read([("auto_start", "true")], true);
        assert_eq!(settings.auto_start, None);
        assert_eq!(unreadable, ["auto_start"]);
    }

    #[test]
    fn a_task_stores_the_limit_of_failed_attempts_and_no_other_value_of_the_pace() {
        let (settings, unreadable) = TaskSettings::read([("max_ci_bounces", "5")]);
        assert_eq!(settings.max_ci_bounces, Some(5));
        assert!(unreadable.is_empty());
        for row in [
            ("max_ci_bounces", "21"),
            ("auto_start", "on"),
            ("max_waiting_in_plan", "2"),
            ("review_reminder_hours", "2"),
        ] {
            let (settings, unreadable) = TaskSettings::read([row]);
            assert_eq!(settings, TaskSettings::default(), "{row:?}");
            assert_eq!(unreadable, [row.0]);
        }
    }

    #[test]
    fn a_value_of_the_pace_is_written_read_and_parsed() {
        for (setting, name, text, value) in [
            (
                CoordinatorSetting::MaxCiBounces(5),
                "max_ci_bounces",
                "5",
                json!(5),
            ),
            (
                CoordinatorSetting::AutoStart(true),
                "auto_start",
                "on",
                json!(true),
            ),
            (
                CoordinatorSetting::AutoStart(false),
                "auto_start",
                "off",
                json!(false),
            ),
            (
                CoordinatorSetting::MaxWaitingInPlan(100),
                "max_waiting_in_plan",
                "100",
                json!(100),
            ),
            (
                CoordinatorSetting::ReviewReminderHours(720),
                "review_reminder_hours",
                "720",
                json!(720),
            ),
        ] {
            assert_eq!((setting.name(), &*setting.value_text()), (name, text));
            assert_eq!(CoordinatorSetting::parse(name, text), Some(setting));
            let wire = json!({"setting": name, "value": value});
            assert_eq!(serde_json::to_value(setting).unwrap(), wire);
        }
        assert_eq!(CoordinatorSetting::parse("max_ci_bounces", "0"), None);
        assert_eq!(CoordinatorSetting::parse("memory", "1"), None);

        let task = TaskSetting::parse("max_ci_bounces", "20").unwrap();
        assert_eq!(task, TaskSetting::MaxCiBounces(20));
        assert_eq!((task.name(), &*task.value_text()), ("max_ci_bounces", "20"));
        for name in ["auto_start", "max_waiting_in_plan", "review_reminder_hours"] {
            assert_eq!(TaskSetting::parse(name, "1"), None, "{name}");
        }
    }

    /// FR-022: each item is returned as often as its own limit says; the count stays.
    #[test]
    fn failed_checks_block_each_item_at_its_own_limit() {
        let item = |id: &str, limit: u32| Item {
            max_ci_bounces: limit,
            ..Item::new(
                id,
                "c1",
                "a",
                ItemState::Open(Open {
                    phase: Phase::Ci,
                    since: 0,
                    slot: Slot::Taken,
                    want: Some(Want {
                        to: Phase::Implement,
                        cause: MoveCause::ChecksFailed,
                        since: 0,
                    }),
                    blocks: BTreeSet::new(),
                }),
            )
        };
        let mut board = Board {
            items: vec![item("strict", 1), item("patient", 2)],
            global_cap: 8,
            ..Board::default()
        };
        settle(&mut board, 1);
        let asks = |id: &str| {
            let open = board.item(id).unwrap().open().unwrap();
            open.blocks.contains(&BlockCause::BounceLimit)
        };
        assert!(asks("strict"));
        assert!(!asks("patient"));
        assert_eq!(board.item("patient").unwrap().bounces, 1);
    }

    /// FR-025: after the hours in force, more or fewer than the built-in 24.
    #[test]
    fn the_reminder_comes_after_the_hours_given() {
        const HOUR: i64 = 3600;
        let clock = ReviewClock {
            waited: 0,
            since: Some(0),
        };
        for hours in [1, 100] {
            let at = i64::from(hours) * HOUR;
            assert!(!clock.is_due(false, hours, at - 1), "{hours}");
            assert!(clock.is_due(false, hours, at), "{hours}");
        }
    }
}
