//! The tool server's policy table (feature 034, data-model TM7; U104–U105 for milestone M3,
//! U106–U114 for milestone M4).
//!
//! `policy::decide` is evaluated before anything changes. A Default session (one running in the
//! project root) is restricted by no worktree operation of the tool server: since constitution
//! 3.1.0 it creates, renames and deletes worktrees through it, each call being the application
//! acting on the session's behalf, a delete after the user confirms it (#2327). An agent may not stop,
//! delete or interrupt its own session, nor delete the worktree it runs in (FR-015). The other
//! destructive operations wait for the user's confirmation (FR-014), and a refusal is always
//! decided before any confirmation.

use std::path::PathBuf;

use micold_core::platform::mcp::errors::ErrorCategory;
use micold_core::platform::mcp::policy::{
    decide, is_self_targeted, role_rows, role_warnings, Caller, ConfirmedOp, CrossSessionAccess,
    PolicyDecision, RoleRow, RoleRules, RuleMode, TargetFacts,
};
use micold_core::platform::mcp::tools::{
    CreateWorktreeRequest, LineCount, NonEmptyText, Operation, SessionRef, WorktreeRef,
};
use micold_core::platform::protocol::messages::AdoptParent;
use micold_core::sessions::occupancy::Additional;
use micold_core::sessions::session::{AiCli, SessionId, SessionLocation};
use micold_core::workspaces::depth::Role;
use micold_core::workspaces::worktree::CreateMode;
use uuid::Uuid;

/// The caller's own session id.
const ME: u128 = 1;
/// Another session of the caller's project.
const OTHER: u128 = 2;

fn caller(location: SessionLocation) -> Caller {
    Caller {
        session: SessionId::from_uuid(Uuid::from_u128(ME)),
        project: PathBuf::from("/work/project"),
        location,
        provider: AiCli::ClaudeCode,
        role: Role::Worker,
        rules: RoleRules::default(),
    }
}

fn create_worktree() -> Operation {
    Operation::CreateWorktree(CreateWorktreeRequest::Literal {
        branch: "feat-x".into(),
        name: None,
        mode: CreateMode::NewBranch,
        start: None,
        parent: None,
    })
}

fn decide_for(location: SessionLocation, operation: &Operation) -> PolicyDecision {
    decide(
        &caller(location),
        operation,
        &TargetFacts::default(),
        CrossSessionAccess::default(),
    )
}

/// U104 (constitution 1.7.0, Principle III's exception): a Default session may create a worktree
/// through the tool server, in every create mode.
#[test]
fn a_default_caller_may_create_a_worktree() {
    for mode in [
        CreateMode::NewBranch,
        CreateMode::ReuseLocal,
        CreateMode::TrackRemote {
            remote: "origin".into(),
        },
    ] {
        let operation = Operation::CreateWorktree(CreateWorktreeRequest::Literal {
            branch: "feat-x".into(),
            name: None,
            mode: mode.clone(),
            start: None,
            parent: None,
        });
        assert_eq!(
            decide_for(SessionLocation::Default, &operation),
            PolicyDecision::Proceed,
            "{mode:?}"
        );
    }
}

/// FR-015: the audit names the branch, the name, or `#<issue>`; a derived request is allowed from
/// a Default session too.
#[test]
fn a_derived_create_is_allowed_and_audited_by_name_or_issue() {
    let derived = |name: Option<&str>, issue: Option<u32>| {
        Operation::CreateWorktree(CreateWorktreeRequest::Derived {
            type_: None,
            ticket: None,
            name: name.map(str::to_string),
            github_issue: issue,
            start: None,
            parent: None,
        })
    };
    assert_eq!(derived(Some("login"), None).audit_target(), "login");
    assert_eq!(derived(None, Some(7)).audit_target(), "#7");
    assert_eq!(create_worktree().audit_target(), "feat-x");
    assert_eq!(
        decide_for(SessionLocation::Default, &derived(Some("login"), None)),
        PolicyDecision::Proceed
    );
}

#[test]
fn a_worktree_caller_may_create_a_worktree() {
    assert_eq!(
        decide_for(SessionLocation::Worktree("b".into()), &create_worktree()),
        PolicyDecision::Proceed
    );
}

#[test]
fn a_default_caller_proceeds_on_every_operation_that_needs_no_confirmation() {
    for operation in [
        Operation::Whoami,
        Operation::ListWorktrees { parent: None },
        create_worktree(),
        Operation::CreateSession {
            worktree: WorktreeRef::Named("b".into()),
            ai_cli: None,
            prompt: None,
            additional: Additional::No,
            parameters: Default::default(),
        },
    ] {
        assert_eq!(
            decide_for(SessionLocation::Default, &operation),
            PolicyDecision::Proceed,
            "a Default caller proceeds on an operation that needs no confirmation: {operation:?}"
        );
    }
}

/// FR-015: the read-only operations proceed, absolutely, for a worktree caller and a Default one.
#[test]
fn the_read_only_operations_proceed_for_a_worktree_caller_and_a_default_caller() {
    for operation in [
        Operation::Whoami,
        Operation::Neighbourhood,
        Operation::StartCapacity,
        Operation::ListWorktrees { parent: None },
        Operation::ListBranches,
        Operation::ListSessions { worktree: None },
        Operation::GetSession {
            session: session(ME),
        },
        Operation::GetSession {
            session: session(OTHER),
        },
    ] {
        for location in [in_worktree("b"), SessionLocation::Default] {
            assert_eq!(
                decide_for(location.clone(), &operation),
                PolicyDecision::Proceed,
                "a read-only operation needs no confirmation: {operation:?} from {location:?}"
            );
        }
    }
}

/// Spec 2449 FR-008 (T008): `start_capacity` is open to any role and falls under no role row, so
/// no rule mode can refuse or warn about it.
#[test]
fn start_capacity_is_open_to_any_role_and_falls_under_no_role_row() {
    for role in [Role::Worker, Role::Coordinator] {
        let mut who = caller(in_worktree("b"));
        who.role = role;
        assert!(
            micold_core::platform::mcp::policy::role_rows(&who, &Operation::StartCapacity)
                .is_empty()
        );
        assert!(
            micold_core::platform::mcp::policy::role_warnings(&who, &Operation::StartCapacity)
                .is_empty()
        );
        assert_eq!(
            decide(
                &who,
                &Operation::StartCapacity,
                &TargetFacts::default(),
                CrossSessionAccess::Off
            ),
            PolicyDecision::Proceed,
            "{role:?}"
        );
    }
}

fn session(n: u128) -> SessionRef {
    SessionRef(Uuid::from_u128(n))
}

fn in_worktree(name: &str) -> SessionLocation {
    SessionLocation::Worktree(name.into())
}

fn rename_worktree(worktree: &str) -> Operation {
    Operation::RenameWorktree {
        worktree: WorktreeRef::Named(worktree.into()),
        display_name: "Renamed".into(),
    }
}

fn delete_worktree(worktree: &str) -> Operation {
    Operation::DeleteWorktree {
        worktree: WorktreeRef::Named(worktree.into()),
        stop_sessions: true,
        delete_branch: false,
    }
}

fn refusal(decision: PolicyDecision) -> micold_core::platform::mcp::errors::OpError {
    match decision {
        PolicyDecision::Refuse(error) => error,
        other => panic!("expected a refusal, got {other:?}"),
    }
}

/// U106′ (#2327, constitution 3.1.0): a Default caller renames a worktree as a worktree caller
/// does, with no refusal and no confirmation.
#[test]
fn a_default_caller_and_a_worktree_caller_may_rename_a_worktree() {
    assert_eq!(
        decide_for(SessionLocation::Default, &rename_worktree("b")),
        PolicyDecision::Proceed
    );
    assert_eq!(
        decide_for(in_worktree("a"), &rename_worktree("b")),
        PolicyDecision::Proceed
    );
    assert_eq!(
        decide_for(in_worktree("b"), &rename_worktree("b")),
        PolicyDecision::Proceed,
        "renaming the caller's own worktree changes only its display name"
    );
}

/// U107′ (#2327, constitution 3.1.0): a Default caller's delete waits for the user's confirmation,
/// with both options carried, exactly as a worktree caller's does.
#[test]
fn a_default_callers_delete_worktree_waits_for_confirmation_like_a_worktree_callers() {
    for stop_sessions in [false, true] {
        for delete_branch in [false, true] {
            let operation = Operation::DeleteWorktree {
                worktree: WorktreeRef::Named("b".into()),
                stop_sessions,
                delete_branch,
            };
            let decision = decide_for(SessionLocation::Default, &operation);
            assert_eq!(
                decision,
                PolicyDecision::Confirm(ConfirmedOp::DeleteWorktree {
                    stop_sessions,
                    delete_branch,
                })
            );
            assert_eq!(decision, decide_for(in_worktree("a"), &operation));
        }
    }
}

/// U108: the session operations are decided the same from the project root as from a worktree.
#[test]
fn a_default_caller_gets_the_same_decision_as_a_worktree_caller_for_session_operations() {
    for operation in [
        Operation::StartSession {
            session: session(OTHER),
            additional: Default::default(),
        },
        Operation::StopSession {
            session: Some(session(OTHER)),
        },
        Operation::StopSession {
            session: Some(session(ME)),
        },
        Operation::InterruptSession {
            session: session(OTHER),
        },
        Operation::InterruptSession {
            session: session(ME),
        },
        Operation::DeleteSession {
            session: Some(session(OTHER)),
        },
        Operation::DeleteSession {
            session: Some(session(ME)),
        },
        Operation::GetSession {
            session: session(OTHER),
        },
        Operation::CreateSession {
            worktree: WorktreeRef::Named("b".into()),
            ai_cli: None,
            prompt: None,
            additional: Additional::No,
            parameters: Default::default(),
        },
        Operation::ListSessions { worktree: None },
        read_output(OTHER),
        send_input(OTHER),
    ] {
        assert_eq!(
            decide_for(SessionLocation::Default, &operation),
            decide_for(in_worktree("b"), &operation),
            "a Default caller is decided as a worktree caller: {operation:?}"
        );
    }
}

/// U109 (#1602): the caller's own worktree gets the same confirmation as any other.
#[test]
fn deleting_the_callers_own_worktree_waits_for_confirmation_and_is_self_targeted() {
    let own = delete_worktree("b");
    assert!(matches!(
        decide_for(in_worktree("b"), &own),
        PolicyDecision::Confirm(ConfirmedOp::DeleteWorktree { .. })
    ));
    assert!(is_self_targeted(&caller(in_worktree("b")), &own));
    assert!(!is_self_targeted(
        &caller(in_worktree("a")),
        &delete_worktree("b")
    ));
    assert!(!is_self_targeted(&caller(SessionLocation::Default), &own));
}

#[test]
fn the_delete_worktree_description_allows_self_delete_with_confirmation() {
    let catalog = micold_core::platform::mcp::tools::catalog();
    let tool = catalog["tools"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["name"] == "delete_worktree")
        .unwrap();
    let text = tool["description"].as_str().unwrap();
    assert!(!text.contains("own worktree cannot"), "{text}");
    assert!(
        text.contains("scheduled") && text.contains("confirms"),
        "{text}"
    );
}

/// U110: the confirmation carries the options the user is asked to allow.
#[test]
fn deleting_another_worktree_waits_for_confirmation() {
    assert_eq!(
        decide_for(in_worktree("a"), &delete_worktree("b")),
        PolicyDecision::Confirm(ConfirmedOp::DeleteWorktree {
            stop_sessions: true,
            delete_branch: false,
        })
    );
}

/// U111: a session may stop itself (#1602, FR-011), by an omitted id or its own; the user confirms.
#[test]
fn stop_session_on_self_or_another_session_is_confirmed() {
    for session in [None, Some(session(ME)), Some(session(OTHER))] {
        for location in [in_worktree("b"), SessionLocation::Default] {
            assert_eq!(
                decide_for(location, &Operation::StopSession { session }),
                PolicyDecision::Confirm(ConfirmedOp::StopSession)
            );
        }
    }
}

/// U112
#[test]
fn delete_session_on_self_or_another_session_is_confirmed() {
    for session in [None, Some(session(ME)), Some(session(OTHER))] {
        for location in [in_worktree("b"), SessionLocation::Default] {
            assert_eq!(
                decide_for(location, &Operation::DeleteSession { session }),
                PolicyDecision::Confirm(ConfirmedOp::DeleteSession)
            );
        }
    }
}

/// The prompt and the deferred path treat an omitted or own id as the caller itself.
#[test]
fn a_stop_or_delete_of_the_caller_is_self_targeted() {
    let me = caller(in_worktree("b"));
    for (session, own) in [
        (None, true),
        (Some(session(ME)), true),
        (Some(session(OTHER)), false),
    ] {
        for op in [
            Operation::StopSession { session },
            Operation::DeleteSession { session },
        ] {
            assert_eq!(is_self_targeted(&me, &op), own, "{op:?}");
        }
    }
}

/// U113: interrupting its own turn would abort the call awaiting the result (decision D2).
#[test]
fn interrupt_session_on_self_is_invalid_input_and_on_another_session_confirmed() {
    let error = refusal(decide_for(
        in_worktree("b"),
        &Operation::InterruptSession {
            session: session(ME),
        },
    ));
    assert_eq!(error.category, ErrorCategory::InvalidInput);
    assert_eq!(
        decide_for(
            in_worktree("b"),
            &Operation::InterruptSession {
                session: session(OTHER)
            }
        ),
        PolicyDecision::Confirm(ConfirmedOp::InterruptSession)
    );
}

/// U114
#[test]
fn start_session_proceeds_on_any_session() {
    for target in [ME, OTHER] {
        assert_eq!(
            decide_for(
                in_worktree("b"),
                &Operation::StartSession {
                    session: session(target),
                    additional: Default::default(),
                }
            ),
            PolicyDecision::Proceed
        );
    }
}

// --- Milestone M6: the cross-session tools under the user's option (FR-015, FR-016) ---

const EVERY_ACCESS: [CrossSessionAccess; 3] = [
    CrossSessionAccess::Auto,
    CrossSessionAccess::ConfirmEachSend,
    CrossSessionAccess::Off,
];

fn read_output(target: u128) -> Operation {
    Operation::ReadSessionOutput {
        session: session(target),
        lines: LineCount::DEFAULT,
    }
}

fn send_input(target: u128) -> Operation {
    Operation::SendSessionInput {
        session: session(target),
        text: NonEmptyText::new("carry on").expect("non-empty"),
    }
}

fn decide_at(access: CrossSessionAccess, operation: &Operation) -> PolicyDecision {
    decide(
        &caller(in_worktree("b")),
        operation,
        &TargetFacts::default(),
        access,
    )
}

/// U115: reading is never confirmed; only Off closes it.
#[test]
fn read_session_output_proceeds_at_auto_and_confirm_each_send_and_is_refused_at_off() {
    assert_eq!(
        decide_at(CrossSessionAccess::Auto, &read_output(OTHER)),
        PolicyDecision::Proceed
    );
    assert_eq!(
        decide_at(CrossSessionAccess::ConfirmEachSend, &read_output(OTHER)),
        PolicyDecision::Proceed,
        "Confirm each send asks about sends only (FR-016)"
    );
    let error = refusal(decide_at(CrossSessionAccess::Off, &read_output(OTHER)));
    assert_eq!(error.category, ErrorCategory::RefusedByPolicy);
    assert!(
        error.message.contains("Settings"),
        "the refusal says where the user turned it off: {}",
        error.message
    );
}

/// U116
#[test]
fn send_session_input_proceeds_at_auto_is_confirmed_at_confirm_each_send_and_refused_at_off() {
    assert_eq!(
        decide_at(CrossSessionAccess::Auto, &send_input(OTHER)),
        PolicyDecision::Proceed
    );
    assert_eq!(
        decide_at(CrossSessionAccess::ConfirmEachSend, &send_input(OTHER)),
        PolicyDecision::Confirm(ConfirmedOp::SendInput)
    );
    let error = refusal(decide_at(CrossSessionAccess::Off, &send_input(OTHER)));
    assert_eq!(error.category, ErrorCategory::RefusedByPolicy);
    assert!(error.message.contains("Settings"), "{}", error.message);
}

/// Spec 1945 (D4): `send_parent_input` is gated as `send_session_input` is, at every option value.
#[test]
fn send_parent_input_is_decided_as_send_session_input() {
    let to_parent = Operation::SendParentInput {
        text: NonEmptyText::new("carry on").expect("non-empty"),
    };
    for access in EVERY_ACCESS {
        assert_eq!(
            decide_at(access, &to_parent),
            decide_at(access, &send_input(OTHER)),
            "{access:?}"
        );
    }
}

/// U117: validation comes before policy, so the caller's own session is invalid input even when
/// the option is Off (contracts/mcp-tools.md *Order of checks*).
#[test]
fn the_cross_session_tools_on_the_callers_own_session_are_invalid_input_at_every_option_value() {
    for access in EVERY_ACCESS {
        for operation in [read_output(ME), send_input(ME)] {
            let error = refusal(decide_at(access, &operation));
            assert_eq!(
                error.category,
                ErrorCategory::InvalidInput,
                "{access:?} {operation:?}"
            );
        }
    }
}

/// FR-016 is a separate option from every other row: it changes no other decision.
#[test]
fn the_option_changes_no_decision_but_the_cross_session_tools() {
    for operation in [
        Operation::Whoami,
        Operation::GetSession {
            session: session(OTHER),
        },
        Operation::StartSession {
            session: session(OTHER),
            additional: Default::default(),
        },
        Operation::StopSession {
            session: Some(session(OTHER)),
        },
        create_worktree(),
    ] {
        for access in EVERY_ACCESS {
            assert_eq!(
                decide_at(access, &operation),
                decide_at(CrossSessionAccess::Auto, &operation),
                "{access:?} {operation:?}"
            );
        }
    }
}

/// A Default caller reads and types like any other caller.
#[test]
fn a_default_caller_gets_the_same_cross_session_decisions_as_a_worktree_caller() {
    for access in EVERY_ACCESS {
        for operation in [read_output(OTHER), send_input(OTHER)] {
            assert_eq!(
                decide(
                    &caller(SessionLocation::Default),
                    &operation,
                    &TargetFacts::default(),
                    access
                ),
                decide_at(access, &operation),
                "{access:?} {operation:?}"
            );
        }
    }
}

/// BUG-2600 (spec 1857 FR-018): the user orders every adoption, and only a session in `default` may
/// ask. No option, role or role rule changes either.
#[test]
fn an_adoption_is_always_confirmed_from_default_and_refused_elsewhere() {
    let adopt = Operation::AdoptWorktree {
        worktree: WorktreeRef::Named("b".into()),
        parent: WorktreeRef::Named("sup".into()),
    };
    for access in EVERY_ACCESS {
        for rules in [RoleRules::default(), RoleRules::BLOCK_ALL] {
            for role in [Role::Worker, Role::Coordinator] {
                let decided = |location| {
                    let caller = Caller {
                        role,
                        rules,
                        ..caller(location)
                    };
                    assert_eq!(role_warnings(&caller, &adopt), [], "{role:?} {rules:?}");
                    decide(&caller, &adopt, &TargetFacts::default(), access)
                };
                assert_eq!(
                    decided(SessionLocation::Default),
                    PolicyDecision::Confirm(ConfirmedOp::AdoptWorktree {
                        dir_name: "b".into(),
                        parent: AdoptParent::Worktree {
                            dir_name: "sup".into(),
                            display_name: "sup".into(),
                        },
                    }),
                    "{access:?} {role:?} {rules:?}"
                );
                for own in ["a", "b", "sup"] {
                    let error = refusal(decided(in_worktree(own)));
                    assert_eq!(
                        error.category,
                        ErrorCategory::RefusedByPolicy,
                        "{own} {access:?} {role:?} {rules:?}"
                    );
                }
            }
        }
    }
}

/// Listing resumable sessions is open to every caller (feature 582, FR-015).
#[test]
fn every_caller_may_list_resumable_sessions() {
    let list = Operation::ListResumableSessions {
        limit: 50,
        offset: 0,
        worktree: None,
    };
    for location in [SessionLocation::Default, in_worktree("a")] {
        assert_eq!(decide_for(location, &list), PolicyDecision::Proceed);
    }
}

/// Feature 776, FR-015, as amended by spec 2415 (FR-001): the explicit request changes the policy
/// decision for `create_session` the same way for every kind of caller and every target: it is
/// refused, and without it the call proceeds.
#[test]
fn the_explicit_request_is_refused_for_every_kind_of_caller_and_target() {
    for location in [
        SessionLocation::Default,
        SessionLocation::Worktree("a".into()),
        SessionLocation::Worktree("b".into()),
    ] {
        for worktree in [WorktreeRef::Default, WorktreeRef::Named("b".into())] {
            let ask = |additional| Operation::CreateSession {
                worktree: worktree.clone(),
                ai_cli: None,
                prompt: None,
                additional,
                parameters: Default::default(),
            };
            let at = format!("{location:?} {worktree:?}");
            assert_eq!(
                decide_for(location.clone(), &ask(Additional::No)),
                PolicyDecision::Proceed,
                "{at}"
            );
            let error = refusal(decide_for(location.clone(), &ask(Additional::Yes)));
            assert_eq!(error.category, ErrorCategory::RefusedByPolicy, "{at}");
        }
    }
}

/// Feature 946 (D4, D5): a report changes only a comment's status, so it proceeds without a
/// confirmation for a worktree caller and for a Default caller, whatever the cross-session option.
#[test]
fn report_review_comment_proceeds_for_a_worktree_caller_and_a_default_caller() {
    let operation = Operation::ReportReviewComment {
        comment: micold_core::review::comment::CommentRef::parse("C-1a2b3c4d").unwrap(),
        outcome: micold_core::review::comment::Outcome::Answered,
        reply: "Not needed".into(),
    };
    for location in [in_worktree("b"), SessionLocation::Default] {
        for access in EVERY_ACCESS {
            assert_eq!(
                decide(
                    &caller(location.clone()),
                    &operation,
                    &TargetFacts::default(),
                    access
                ),
                PolicyDecision::Proceed,
                "{location:?} {access:?}"
            );
        }
    }
}

/// Spec 2415, FR-001, FR-002 (SC-003): an agent never lifts the one-session binding. Both session
/// tools are refused by policy with the flag, for every AI CLI, from a Default and a worktree caller;
/// without it they proceed.
#[test]
fn an_agent_may_not_ask_for_a_session_beside_the_bound_one() {
    let with = |additional| {
        let mut ops = vec![Operation::StartSession {
            session: session(OTHER),
            additional,
        }];
        for ai_cli in AiCli::ALL.map(Some).into_iter().chain([None]) {
            for worktree in [WorktreeRef::Default, WorktreeRef::Named("b".into())] {
                ops.push(Operation::CreateSession {
                    worktree,
                    ai_cli,
                    prompt: None,
                    additional,
                    parameters: Default::default(),
                });
            }
        }
        ops
    };
    for location in [SessionLocation::Default, in_worktree("b")] {
        for operation in with(Additional::Yes) {
            let error = refusal(decide_for(location.clone(), &operation));
            assert_eq!(
                error.category,
                ErrorCategory::RefusedByPolicy,
                "{operation:?}"
            );
            assert!(error.message.contains("bound to one session"), "{error:?}");
        }
        for operation in with(Additional::No) {
            assert_eq!(
                decide_for(location.clone(), &operation),
                PolicyDecision::Proceed,
                "{operation:?}"
            );
        }
    }
}

// --- spec 2416 (M3): role policy rows ---

fn as_role(role: Role, rules: RoleRules) -> Caller {
    Caller {
        role,
        rules,
        ..caller(SessionLocation::Worktree("w".into()))
    }
}

fn other() -> Option<SessionRef> {
    Some(SessionRef(Uuid::from_u128(OTHER)))
}

fn create_session() -> Operation {
    Operation::CreateSession {
        worktree: WorktreeRef::Default,
        prompt: None,
        ai_cli: None,
        additional: Additional::No,
        parameters: Default::default(),
    }
}

/// Each row with the operation that falls under it, for a worker (FR-001).
fn worker_rows() -> Vec<(Operation, RoleRow)> {
    vec![
        (create_session(), RoleRow::WorkerCreateSession),
        (create_worktree(), RoleRow::WorkerCreateWorktree),
        (
            Operation::DeleteSession { session: other() },
            RoleRow::WorkerDelete,
        ),
        (
            Operation::DeleteWorktree {
                worktree: WorktreeRef::Named("x".into()),
                stop_sessions: false,
                delete_branch: false,
            },
            RoleRow::WorkerDelete,
        ),
        (
            Operation::StopSession { session: other() },
            RoleRow::WorkerStop,
        ),
        (
            Operation::InterruptSession {
                session: other().unwrap(),
            },
            RoleRow::WorkerInterrupt,
        ),
    ]
}

#[test]
fn a_blocked_worker_row_refuses_with_its_code_and_reason() {
    for (operation, row) in worker_rows() {
        assert_eq!(
            role_rows(&as_role(Role::Worker, RoleRules::default()), &operation),
            vec![row]
        );
        let PolicyDecision::Refuse(error) = decide(
            &as_role(Role::Worker, RoleRules::BLOCK_ALL),
            &operation,
            &TargetFacts::default(),
            CrossSessionAccess::default(),
        ) else {
            panic!("{operation:?} is refused in block mode");
        };
        assert_eq!(error.category, ErrorCategory::RefusedByPolicy);
        assert_eq!(error.message, format!("{}: {}", row.code(), row.reason()));
    }
}

#[test]
fn a_row_in_warn_mode_lets_the_call_through_and_reports_the_row() {
    for (operation, row) in worker_rows() {
        let worker = as_role(Role::Worker, RoleRules::default());
        assert!(
            !matches!(
                decide(
                    &worker,
                    &operation,
                    &TargetFacts::default(),
                    CrossSessionAccess::default()
                ),
                PolicyDecision::Refuse(_)
            ),
            "{operation:?} is not refused while its row warns"
        );
        assert_eq!(role_warnings(&worker, &operation), vec![row]);
    }
    let rules = RoleRules {
        worker_create_session: RuleMode::Block,
        ..RoleRules::default()
    };
    let worker = as_role(Role::Worker, rules);
    assert!(
        role_warnings(&worker, &create_session()).is_empty(),
        "a blocked row is no warning"
    );
}

#[test]
fn a_coordinator_falls_under_no_worker_row() {
    for (operation, _) in worker_rows() {
        assert!(role_rows(
            &as_role(Role::Coordinator, RoleRules::BLOCK_ALL),
            &operation
        )
        .is_empty());
    }
}

#[test]
fn a_worker_may_still_stop_or_delete_itself() {
    let worker = as_role(Role::Worker, RoleRules::BLOCK_ALL);
    for operation in [
        Operation::StopSession { session: None },
        Operation::DeleteSession { session: None },
        Operation::DeleteWorktree {
            worktree: WorktreeRef::Named("w".into()),
            stop_sessions: true,
            delete_branch: false,
        },
    ] {
        assert!(role_rows(&worker, &operation).is_empty(), "{operation:?}");
    }
}

#[test]
fn a_parent_passed_by_any_agent_is_refused_in_block_mode() {
    let with_parent = Operation::CreateWorktree(CreateWorktreeRequest::Literal {
        branch: "feat-x".into(),
        name: None,
        mode: CreateMode::NewBranch,
        start: None,
        parent: Some(WorktreeRef::Default),
    });
    let rules = RoleRules {
        agent_parent: RuleMode::Block,
        ..RoleRules::default()
    };
    for role in [Role::Worker, Role::Coordinator] {
        let PolicyDecision::Refuse(error) = decide(
            &as_role(role, rules),
            &with_parent,
            &TargetFacts::default(),
            CrossSessionAccess::default(),
        ) else {
            panic!("{role:?} passing parent is refused");
        };
        assert!(
            error.message.starts_with("agent_parent: "),
            "{}",
            error.message
        );
    }
    assert!(
        !role_rows(&as_role(Role::Coordinator, rules), &create_worktree())
            .contains(&RoleRow::AgentParent),
        "no parent, no row"
    );
}

#[test]
fn no_tool_writes_the_repository_so_the_coordinator_row_matches_nothing_yet() {
    let coordinator = as_role(Role::Coordinator, RoleRules::BLOCK_ALL);
    for (operation, _) in worker_rows() {
        assert!(!role_rows(&coordinator, &operation).contains(&RoleRow::CoordinatorWriteRepo));
    }
}

#[test]
fn every_row_has_a_distinct_code_that_names_its_setting() {
    let codes: std::collections::BTreeSet<_> = RoleRow::ALL.iter().map(|r| r.code()).collect();
    assert_eq!(codes.len(), RoleRow::ALL.len());
    for row in RoleRow::ALL {
        let toml = format!("{} = \"block\"", row.code());
        let rules: RoleRules = toml::from_str(&toml).expect("each code is a setting key");
        assert_eq!(rules.mode(row), RuleMode::Block);
        assert_eq!(
            RoleRules::default().mode(row),
            RuleMode::Warn,
            "warn is the default"
        );
    }
}

#[test]
fn every_role_row_has_a_refusal_code_row() {
    for row in RoleRow::ALL {
        let entry =
            micold_core::platform::mcp::errors::refusal(row.code()).expect("a refusal-code row");
        assert_eq!(
            entry.category,
            ErrorCategory::RefusedByPolicy,
            "{}",
            row.code()
        );
        assert_eq!(row.refusal().refusal().code, row.code());
    }
}
