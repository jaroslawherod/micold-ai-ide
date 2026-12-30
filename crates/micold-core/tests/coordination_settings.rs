//! Coordinator-level settings with per-task overrides (#3247): the one resolver (FR-002), the
//! coordinator's values and the approval in force.

use micold_core::coordination::board::AutoFix;
use micold_core::coordination::settings::{
    resolve, Approval, CoordinatorSetting, CoordinatorSettings, InForce, Source,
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
}

/// The requests, replies and rows of the settings (contracts/client-api.md).
mod api {
    use micold_core::coordination::settings::{Approval, CoordinatorSetting, Source};
    use micold_core::platform::client_api::classify::{classify, Access};
    use micold_core::platform::client_api::messages::{
        ApprovalChange, ApprovalConfirmation, ApprovalPreview, ClientRequest, CoordinatorRow,
        CoordinatorSettingChange, OverriddenBy, RequestBody, ServerBody, SettingCoordinator,
        SettingInForce, TaskSettingsRow,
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
        let task = TaskSettingsRow {
            approval: SettingInForce {
                in_force: Approval::Required,
                source: Source::Coordinator,
            },
        };
        assert_eq!(
            serde_json::to_value(task).unwrap(),
            json!({"approval": {"in_force": "required", "source": {"level": "coordinator"}}})
        );

        let overridden = OverriddenBy {
            approval: vec![SettingCoordinator {
                id: "c1".into(),
                name: "api".into(),
            }],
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
                    "source": {"level": "installation"}}]}}});
        let row: CoordinatorRow = serde_json::from_value(wire.clone()).unwrap();
        assert_eq!(serde_json::to_value(row).unwrap(), wire);
    }
}
