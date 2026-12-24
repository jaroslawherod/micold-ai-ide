//! #2341 T002: the project tracker setting (`ProjectTracker::check`, serde) and
//! `GithubRepo::parse_entry`.

use micold_core::trackers::github::{GithubRepo, RepoEntryProblem};
use micold_core::workspaces::project_registry::{
    GithubIssuesLink, JiraLink, ProjectJira, ProjectTracker, TrackerKind, TrackerOrigin,
    TrackerProblem,
};

fn tracker(kind: TrackerKind) -> ProjectTracker {
    ProjectTracker {
        kind,
        github: GithubIssuesLink::default(),
        origin: TrackerOrigin::User,
        notice: None,
        notice_dismissed: false,
    }
}

fn jira(site: &str, key: &str, email: &str) -> ProjectJira {
    ProjectJira {
        connection: Some(JiraLink {
            site: site.into(),
            project_key: key.into(),
            email: email.into(),
        }),
        base_url: None,
    }
}

fn missing(field: &str) -> Result<(), TrackerProblem> {
    let code = format!("missing_jira_field:{field}");
    Err(match field {
        "site" => TrackerProblem::MissingJiraField(
            micold_core::workspaces::project_registry::JiraField::Site,
        ),
        "projectKey" => TrackerProblem::MissingJiraField(
            micold_core::workspaces::project_registry::JiraField::ProjectKey,
        ),
        _ => TrackerProblem::MissingJiraField(
            micold_core::workspaces::project_registry::JiraField::Email,
        ),
    })
    .inspect_err(|p| assert_eq!(p.code(), code, "the wire code names the field"))
}

#[test]
fn jira_with_a_full_connection_passes() {
    let j = jira("https://acme.atlassian.net", "ACME", "a@acme.io");
    assert_eq!(
        tracker(TrackerKind::Jira).check(Some(&j), Some("github.com")),
        Ok(()),
        "a complete connection is accepted"
    );
}

#[test]
fn jira_names_the_first_missing_part_blank_text_counting_as_not_entered() {
    let t = tracker(TrackerKind::Jira);
    let cases = [
        (jira("", "ACME", "a@x.io"), "site"),
        (jira("   ", "", ""), "site"),
        (
            jira("https://a.atlassian.net", " \t", "a@x.io"),
            "projectKey",
        ),
        (jira("https://a.atlassian.net", "", ""), "projectKey"),
        (jira("https://a.atlassian.net", "ACME", "  "), "email"),
    ];
    for (j, field) in cases {
        assert_eq!(
            t.check(Some(&j), None),
            missing(field),
            "the first missing part in site, projectKey, email order is {field}: {j:?}"
        );
    }
}

#[test]
fn jira_without_any_connection_names_the_site() {
    let t = tracker(TrackerKind::Jira);
    assert_eq!(t.check(None, None), missing("site"), "no jira at all");
    assert_eq!(
        t.check(Some(&ProjectJira::default()), None),
        missing("site"),
        "jira settings without a connection"
    );
}

#[test]
fn other_kinds_do_not_need_a_jira_connection() {
    for kind in [TrackerKind::GithubIssues, TrackerKind::None] {
        assert_eq!(
            tracker(kind).check(None, Some("github.com")),
            Ok(()),
            "{kind:?} ignores Jira"
        );
    }
}

#[test]
fn a_repository_on_another_host_than_the_remote_is_refused() {
    let mut t = tracker(TrackerKind::GithubIssues);
    t.github.repository = GithubRepo::parse_entry("acme/app").ok();
    assert!(t.github.repository.is_some(), "fixture parses");
    assert_eq!(
        t.check(None, Some("ghe.corp.example")),
        Err(TrackerProblem::OtherHost("github.com".into())),
        "the repository is on github.com, the remote is elsewhere"
    );
    assert_eq!(
        TrackerProblem::OtherHost("github.com".into()).code(),
        "other_host"
    );
    assert_eq!(
        t.check(None, Some("GitHub.com")),
        Ok(()),
        "host comparison ignores case"
    );
    assert_eq!(
        t.check(None, None),
        Ok(()),
        "no remote host, nothing to compare"
    );
}

#[test]
fn a_repository_override_applies_while_another_tracker_is_chosen() {
    let mut t = tracker(TrackerKind::None);
    t.github.repository = GithubRepo::parse_entry("acme/app").ok();
    assert_eq!(
        t.check(None, Some("ghe.corp.example")),
        Err(TrackerProblem::OtherHost("github.com".into())),
        "a kept repository is still checked (FR-015: kept values stay valid)"
    );
}

#[test]
fn parse_entry_reads_every_form_as_one_repository() {
    let want = GithubRepo::parse_entry("acme/app").expect("owner/name");
    for text in [
        "https://github.com/acme/app",
        "https://github.com/acme/app.git",
        "https://github.com/acme/app/",
        "git@github.com:acme/app.git",
        "ssh://git@github.com/acme/app",
        "acme/app.git",
        "  acme/app  ",
    ] {
        assert_eq!(
            GithubRepo::parse_entry(text),
            Ok(want.clone()),
            "{text:?} names acme/app"
        );
    }
    assert_eq!((want.owner(), want.name()), ("acme", "app"));
}

#[test]
fn parse_entry_refuses_another_host_and_junk_with_the_reason() {
    assert_eq!(
        GithubRepo::parse_entry("https://gitlab.com/acme/app"),
        Err(RepoEntryProblem::OtherHost("gitlab.com".into())),
        "another host is named"
    );
    for junk in [
        "not a repo",
        "",
        "  ",
        "acme",
        "a/b/c",
        "acme/",
        "/app",
        "../x",
    ] {
        assert_eq!(
            GithubRepo::parse_entry(junk),
            Err(RepoEntryProblem::NotARepository),
            "{junk:?} is not a repository"
        );
    }
}

#[test]
fn tracker_serde_matches_the_contract() {
    let t = tracker(TrackerKind::Jira);
    let want = r#"{"kind":"jira","github":{"repository":null},"origin":"user","notice":null,"noticeDismissed":false}"#;
    assert_eq!(
        serde_json::to_string(&t).unwrap(),
        want,
        "camelCase, null repository and notice"
    );
    assert_eq!(serde_json::from_str::<ProjectTracker>(want).unwrap(), t);
}

#[test]
fn tracker_serde_defaults_and_camel_case_variants() {
    let t: ProjectTracker = serde_json::from_str(
        r#"{"kind":"githubIssues","github":{},"origin":"migrated","notice":"githubIssuesTurnedOff"}"#,
    )
    .expect("noticeDismissed and repository may be absent");
    assert!(!t.notice_dismissed, "noticeDismissed defaults to false");
    assert_eq!(t.kind, TrackerKind::GithubIssues);
    assert_eq!(t.origin, TrackerOrigin::Migrated);
    assert!(t.notice.is_some());
}

#[test]
fn the_github_repository_serializes_as_owner_and_name() {
    let mut t = tracker(TrackerKind::GithubIssues);
    t.github.repository = GithubRepo::parse_entry("acme/app").ok();
    let v = serde_json::to_value(&t).unwrap();
    assert_eq!(
        v["github"]["repository"],
        serde_json::json!({"owner":"acme","name":"app"}),
        "the existing GithubRepo wire form"
    );
    assert_eq!(serde_json::from_value::<ProjectTracker>(v).unwrap(), t);
}

/// #2341 T023: the tracker a work order carries.
mod in_work_orders {
    use super::*;
    use micold_core::coordination::work_order::{
        build_location_order, build_work_order, takes_issue_tracker, OrderRequest, OrderTracker,
        TaskId, CAP_ISSUE_TRACKER,
    };
    use micold_core::workspaces::project_identity::ProjectIdentity;
    use micold_core::workspaces::project_registry::{ProjectEntry, ProjectTokenChoice};

    fn entry(tracker: Option<ProjectTracker>) -> ProjectEntry {
        let mut entry = ProjectEntry::new(
            ProjectIdentity::new("remote:github.com/acme/app".to_owned()).unwrap(),
        );
        entry.tracker = tracker;
        entry
    }

    fn request() -> OrderRequest {
        OrderRequest {
            task_id: TaskId::new("t1"),
            branch: "fix-1".into(),
            mode: Default::default(),
            issue: None,
            session: None,
        }
    }

    #[test]
    fn a_set_tracker_rides_every_order_and_round_trips_in_camel_case() {
        let mut t = tracker(TrackerKind::GithubIssues);
        t.github.repository = GithubRepo::parse_entry("acme/issues").ok();
        let entry = entry(Some(t));
        let none = ProjectTokenChoice::None;
        let worktree = build_work_order(&entry, &none, request()).unwrap().order;
        let location = build_location_order(&entry, &none, TaskId::new("l"), "")
            .unwrap()
            .order;
        for order in [worktree, location] {
            let want = OrderTracker {
                kind: TrackerKind::GithubIssues,
                github_repository: GithubRepo::parse_entry("acme/issues").ok(),
            };
            assert_eq!(order.tracker, Some(want));
            let wire = serde_json::to_value(&order).unwrap();
            assert_eq!(
                wire["tracker"],
                serde_json::json!({"kind":"githubIssues","githubRepository":{"owner":"acme","name":"issues"}})
            );
            let back: micold_core::coordination::work_order::WorkOrder =
                serde_json::from_value(wire).unwrap();
            assert_eq!(back, order);
            assert_eq!(back.without_tracker().tracker, None);
        }
    }

    #[test]
    fn no_tracker_leaves_the_field_off_the_wire_for_old_readers() {
        let order = build_work_order(&entry(None), &ProjectTokenChoice::None, request())
            .unwrap()
            .order;
        assert_eq!(order.tracker, None);
        let wire = serde_json::to_value(&order).unwrap();
        assert!(wire.get("tracker").is_none(), "absent: {wire}");
        let old: micold_core::coordination::work_order::WorkOrder =
            serde_json::from_value(wire).unwrap();
        assert_eq!(old.tracker, None, "an order without it reads as none");
    }

    #[test]
    fn the_capability_is_named_and_read_from_the_announcement() {
        assert_eq!(CAP_ISSUE_TRACKER, "issue-tracker/1");
        let announced = vec!["work-order/1".to_owned(), CAP_ISSUE_TRACKER.to_owned()];
        assert!(takes_issue_tracker(&announced));
        assert!(!takes_issue_tracker(&announced[..1]));
    }
}
