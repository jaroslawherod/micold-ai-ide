//! The gate of a start (#2816 T015, T018; FR-008, FR-010, FR-022): refused before anything is
//! created and before a place on the board is taken, and what the board keeps of it.

use std::cell::RefCell;

use micold_core::orchestrator::access::{
    AccessRefusal, AuthorAccess, MissingItem, ProjectAccess, RepositoryAccess, TokenReason,
};
use micold_core::orchestrator::board::Phase;
use micold_core::orchestrator::queue::Enqueue;
use micold_core::orchestrator::repository::Repository;
use micold_core::orchestrator::{MemoryUnitStore, TenantId};
use micold_core::protocol::messages::CoordinatorCallError;
use micold_daemon::orchestrator::db::messages::SqlMessageStore;
use micold_daemon::orchestrator::db::projects::ProjectRow;
use micold_daemon::orchestrator::db::queue::SqlQueueStore;
use micold_daemon::orchestrator::outbox::Outbox;
use micold_daemon::orchestrator::project_access;
use micold_daemon::orchestrator::queue::{admit, cancel, link_start, QueueEnv};

use crate::coordinator_calls::{api, World};
use crate::store_support::dialect_handles;

const P: &str = "remote:github.com/o/api";
const CALL: &str = r#"{"project":"shop","branch":"b"}"#;

fn access(token: RepositoryAccess, author: AuthorAccess) -> ProjectAccess {
    ProjectAccess {
        project: "shop".to_owned(),
        repositories: vec![token],
        author,
    }
}

fn no_token() -> RepositoryAccess {
    RepositoryAccess::missing("api", TokenReason::None, vec![])
}

#[test]
fn a_create_worktree_that_misses_something_is_refused_with_all_of_it_and_asks_no_daemon() {
    let w = World::new();
    let create = |access| w.create_with(&w.caller(), CALL, vec![api()], &[], Ok(access));
    let refused = create(access(no_token(), AuthorAccess::Missing)).unwrap_err();
    assert_eq!(refused.code, "access_missing");
    let missing = refused.access.unwrap().missing;
    assert!(
        matches!(
            &missing[..],
            [MissingItem::Token { .. }, MissingItem::Author]
        ),
        "{missing:?}"
    );
    let several = CoordinatorCallError::new(project_access::SEVERAL_REPOSITORIES, "several");
    let refused = w
        .create_with(&w.caller(), CALL, vec![api()], &[], Err(several))
        .unwrap_err();
    assert_eq!(refused.code, "several_repositories");
    assert_eq!(w.asked(), 0, "a refused start asks no daemon for anything");

    // GitHub that says nothing refuses nothing.
    let unknown = RepositoryAccess::not_verified("api");
    create(access(unknown, AuthorAccess::Project)).unwrap();
}

#[test]
fn a_project_with_no_author_goes_to_the_daemon_that_has_one() {
    let token = || RepositoryAccess::present("api");
    for (author, want) in [(AuthorAccess::Daemon, "d2"), (AuthorAccess::Project, "d1")] {
        let w = World::new();
        w.hosts("d2");
        let args = (w.caller(), access(token(), author));
        w.create_with(&args.0, CALL, vec![api()], &["d2"], Ok(args.1))
            .unwrap();
        assert_eq!(w.unit_daemon(), want, "{author:?}");
    }
    // Its daemon is gone meanwhile: no room, not a missing author.
    let w = World::new();
    let gone = access(token(), AuthorAccess::Daemon);
    let refused = w
        .create_with(&w.caller(), CALL, vec![api()], &[], Ok(gone))
        .unwrap_err();
    assert_eq!(refused.code, "no_capacity");
    assert_eq!(w.asked(), 0);
}

/// Before the daemons have reported, nobody knows of an author: not missing, and no room yet.
#[test]
fn a_start_before_any_daemon_reported_its_author_finds_no_room() {
    let w = World::new();
    let unknown = access(RepositoryAccess::present("api"), AuthorAccess::Unknown);
    let refused = w
        .create_with(&w.caller(), CALL, vec![api()], &[], Ok(unknown))
        .unwrap_err();
    assert_eq!(refused.code, "no_capacity");
    assert!(refused.message.contains("room"), "{}", refused.message);
    assert_eq!(refused.access, None);
    assert_eq!(w.asked(), 0);
}

/// A worker is handed the access of the project its repository's URL names, so a project left with
/// another one's repository is refused as one with several is, until that is the project's own.
#[test]
fn a_project_whose_one_repository_is_another_projects_is_refused() {
    let repository = |url: Option<&str>| Repository {
        id: "r1".into(),
        label: "lib".into(),
        url: url.map(str::to_owned),
        default_branch: None,
        harness: true,
    };
    let judge = |repositories| {
        project_access::one_of_its_own(&ProjectRow {
            identity: P.into(),
            name: "shop".into(),
            repositories,
            ..ProjectRow::default()
        })
        .map_err(|refused| (refused.code, refused.message))
    };
    let own = Some("https://github.com/o/api.git");
    assert_eq!(judge(vec![repository(own)]), Ok(()));
    assert_eq!(judge(vec![repository(None)]), Ok(()));
    let foreign = Some("https://github.com/o/lib");
    let (code, message) = judge(vec![repository(foreign)]).unwrap_err();
    assert_eq!(code, "several_repositories");
    assert!(
        message.contains("lib") && message.contains("shop"),
        "{message}"
    );
    let (code, message) = judge(vec![repository(own), repository(foreign)]).unwrap_err();
    assert_eq!(code, "several_repositories");
    assert!(message.contains("has several repositories"), "{message}");
}

/// FR-022's rule for a named daemon has no caller: the call takes a project and a branch.
#[test]
fn a_daemon_a_create_worktree_names_is_not_read() {
    let w = World::new();
    let named = r#"{"project":"shop","branch":"b","daemon":"d2"}"#;
    w.create(&w.caller(), named, vec![api()]).unwrap();
    assert_eq!(w.unit_daemon(), "d1");
    let catalog = micold_core::mcp::tools::catalog().to_string();
    assert!(catalog.contains("create_worktree") && !catalog.contains("\"daemon\":{"));
}

/// A start refused for the project's access stays in TODO, takes no place and keeps the reason
/// until its next start, or until it is cancelled.
#[test]
fn the_board_keeps_the_reason_of_the_last_refused_start_only() {
    for (name, handle, _keep) in dialect_handles() {
        let queue = SqlQueueStore::new(std::sync::Arc::clone(&handle), TenantId::default());
        let messages = SqlMessageStore::new(handle, TenantId::default());
        let (units, outbox) = (MemoryUnitStore::default(), Outbox::default());
        let env = QueueEnv {
            queue: &queue,
            messages: &messages,
            units: &units,
            outbox: &outbox,
            now: 10,
        };
        let selection = [P.to_owned()];
        let enqueue = |title, after| {
            let new = Enqueue {
                project: P,
                title,
                brief: "do it",
                after,
            };
            let t = queue.enqueue("c1", new, &selection, 5).unwrap().unwrap();
            t.task.id
        };
        let task = enqueue("one", None);
        let kept = |id: &str| queue.get(id).unwrap().unwrap().start_refusal;
        let asked = RefCell::new(Vec::new());
        let start = |who: &str, id: &str, access: &ProjectAccess| {
            admit(&env, who, &selection, id, false, &mut |project| {
                assert!(queue.get(id).unwrap().unwrap().place_in(Phase::Todo));
                asked.borrow_mut().push(project.to_owned());
                project_access::admit(access)
            })
        };
        let good = access(RepositoryAccess::present("api"), AuthorAccess::Project);
        let bad = access(no_token(), AuthorAccess::Project);

        let refused = start("c1", &task, &bad).unwrap_err();
        assert_eq!(refused.code, AccessRefusal::CODE, "{name}");
        assert_eq!(kept(&task), refused.access, "{name}");
        assert!(kept(&task).is_some(), "{name}");
        assert!(queue.get(&task).unwrap().unwrap().place_in(Phase::Todo));

        // Another coordinator's call changes nothing and asks nothing.
        assert_eq!(start("c2", &task, &bad).unwrap_err().code, "unknown_task");
        assert!(kept(&task).is_some(), "{name}");
        assert_eq!(asked.borrow().len(), 1, "{name}");

        // The setting is saved: the task starts, and a start that then finds no room says only that.
        start("c1", &task, &good).unwrap();
        assert_eq!(kept(&task), None, "{name}");
        let full = CoordinatorCallError::new("no_capacity", "no host has room");
        link_start(&env, &task, Err(full)).unwrap_err();
        assert_eq!(kept(&task), None, "{name}");

        // Refused by the queue's rules: GitHub is not asked, and the older reason goes.
        start("c1", &task, &bad).unwrap_err();
        assert!(kept(&task).is_some(), "{name}");
        let before = asked.borrow().len();
        let later = enqueue("two", Some(task.as_str()));
        assert_eq!(start("c1", &later, &bad).unwrap_err().code, "task_waiting");
        assert_eq!(asked.borrow().len(), before, "{name}");
        cancel(&env, "c1", &task).unwrap();
        assert_eq!(kept(&task), None, "{name}");
    }
}
