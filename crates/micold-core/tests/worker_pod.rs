//! #2915 T003: every transition of a worker pod's start and release (data-model *States*, FR-008
//! to FR-013, FR-017 to FR-019, FR-021).

use micold_core::coordination::coordinator_pod::TemplateSeen;
use micold_core::coordination::worker_pod::{
    step, Accepted, Bounds, Change, CloneSeen, Effect, Ended, Failure, InstanceSeen, NoWorker,
    Over, Seen, SessionSeen, StartSeen, StartStep, UnsavedSeen, WorkerCause, WorkerRecord,
    WorkerState,
};

const T0: i64 = 1_000;

fn accepted() -> WorkerRecord {
    WorkerRecord::accepted(
        Accepted {
            unit: "u1".into(),
            coordinator: "c1".into(),
            project: "p".into(),
            branch: "feat/x".into(),
            worktree: "x".into(),
            task: Some("t1".into()),
            start_id: "s1".into(),
            has_prompt: true,
            session: Default::default(),
        },
        T0,
    )
}

/// Nothing was observed but the time and the id for a next instance.
fn seen(now: i64) -> Seen {
    Seen::nothing(now, "i-next")
}

fn at(step_: StartStep, attempts: u32) -> WorkerRecord {
    WorkerRecord {
        step: Some(step_),
        instance: Some("i1".into()),
        attempts,
        online_at: (step_ != StartStep::Pod).then_some(T0),
        ..accepted()
    }
}

/// Whether the unit of a worker in `state` is not over.
fn lives(state: WorkerState) -> bool {
    matches!(state, WorkerState::Running | WorkerState::Unreachable)
}

fn in_state(state: WorkerState) -> WorkerRecord {
    WorkerRecord {
        state,
        step: None,
        briefed: true,
        running_since: Some(T0),
        over: (!lives(state)).then_some(Over::Closed),
        over_at: (!lives(state)).then_some(T0),
        ..at(StartStep::Session, 0)
    }
}

fn run(record: &WorkerRecord, seen: &Seen) -> micold_core::coordination::worker_pod::Stepped {
    step(record, seen, &Bounds::default())
}

fn counted(cause: WorkerCause) -> Option<InstanceSeen> {
    Some(InstanceSeen::Failed(Failure::Counted(
        cause,
        Some("why".into()),
    )))
}

#[test]
fn the_id_of_an_instance_is_stored_before_it_is_made() {
    let ready = Seen {
        template: TemplateSeen::Ready,
        ..seen(T0)
    };
    let named = run(&accepted(), &ready);
    assert_eq!(named.record.instance.as_deref(), Some("i-next"));
    assert_eq!(named.record.step, Some(StartStep::Pod));
    assert_eq!(named.effects, [Effect::MakeInstance("i-next".into())]);
    // Cut off between the two: the next tick finds none and makes it under the stored id.
    let again = run(
        &named.record,
        &Seen {
            instance: Some(InstanceSeen::Absent),
            next_instance: "i-other".into(),
            ..seen(T0 + 2)
        },
    );
    assert_eq!(again.record.instance.as_deref(), Some("i-next"));
    assert_eq!(again.effects, [Effect::MakeInstance("i-next".into())]);
}

#[test]
fn a_template_that_was_not_read_decides_nothing_and_a_useless_one_ends_the_start() {
    let waits = run(&accepted(), &seen(T0));
    assert_eq!((waits.record, waits.effects), (accepted(), vec![]));
    for (template, cause) in [
        (TemplateSeen::Missing, WorkerCause::NoTemplate),
        (TemplateSeen::Keep, WorkerCause::RetentionKeep),
    ] {
        let ended = run(
            &accepted(),
            &Seen {
                template,
                ..seen(T0)
            },
        );
        assert_eq!(ended.record.state, WorkerState::Releasing);
        assert_eq!(ended.record.attempts, 0, "a final cause is no attempt");
        assert_eq!(ended.change, Some(Change::NoWorker(NoWorker::Failed)));
        assert_eq!(ended.record.cause.as_deref(), Some(cause.key()));
    }
}

#[test]
fn a_start_goes_from_pod_to_clone_to_session_to_running() {
    let online = Seen {
        instance: Some(InstanceSeen::Running),
        linked: Some(true),
        ..seen(T0 + 60)
    };
    // The instance runs but its daemon is not linked: still waiting.
    let unlinked = Seen {
        linked: Some(false),
        ..online.clone()
    };
    let pod = at(StartStep::Pod, 0);
    assert_eq!(run(&pod, &unlinked).record.step, Some(StartStep::Pod));

    let clone = run(&pod, &online);
    assert_eq!(clone.record.step, Some(StartStep::Clone));
    assert_eq!(clone.record.online_at, Some(T0 + 60));
    assert_eq!(clone.effects, [Effect::Clone]);

    let listed = run(
        &clone.record,
        &Seen {
            clone: Some(CloneSeen::Listed),
            ..online.clone()
        },
    );
    assert_eq!(listed.record.step, Some(StartStep::Workspace));
    assert_eq!(listed.effects, [Effect::StartSession]);

    let made = run(
        &listed.record,
        &Seen {
            start: Some(StartSeen::WorktreeMade),
            ..online.clone()
        },
    );
    assert_eq!(made.record.step, Some(StartStep::Session));
    assert_eq!(made.effects, [Effect::StartSession]);

    // Also straight from `workspace`: a session that is listed already is adopted.
    for from in [listed.record, made.record] {
        let runs = run(
            &from,
            &Seen {
                start: Some(StartSeen::Runs),
                ..online.clone()
            },
        );
        assert_eq!(runs.record.state, WorkerState::Running);
        assert_eq!(runs.record.step, None);
        assert_eq!(runs.record.running_since, Some(T0 + 60));
        assert_eq!(runs.change, Some(Change::Started));
        assert_eq!(runs.effects, [Effect::SendPrompt]);
        // Cut off before the prompt was marked: it is sent again, and once marked never more.
        assert_eq!(run(&runs.record, &online).effects, [Effect::SendPrompt]);
        let sent = run(
            &runs.record,
            &Seen {
                prompt_sent: true,
                ..online.clone()
            },
        );
        assert!(sent.record.briefed && sent.effects.is_empty() && sent.change.is_none());
        assert_eq!(run(&sent.record, &online).effects, []);
    }
}

#[test]
fn a_clone_under_way_is_waited_for_and_asked_for_when_it_is_not_there() {
    let now = |clone, now| Seen {
        clone,
        linked: Some(true),
        instance: Some(InstanceSeen::Running),
        ..seen(now)
    };
    let clone = at(StartStep::Clone, 0);
    let under_way = run(&clone, &now(Some(CloneSeen::UnderWay), T0 + 599));
    assert_eq!(
        (under_way.record, under_way.effects),
        (clone.clone(), vec![])
    );
    let absent = run(&clone, &now(Some(CloneSeen::Absent), T0 + 1));
    assert_eq!(absent.effects, [Effect::Clone]);
    let late = run(&clone, &now(Some(CloneSeen::UnderWay), T0 + 600));
    assert_eq!(late.record.attempts, 1);
    assert_eq!(
        late.record.cause.as_deref(),
        Some(WorkerCause::CloneTimeout.key())
    );
}

#[test]
fn a_failed_attempt_is_counted_and_the_third_ends_the_start() {
    let causes: [(StartStep, Seen, WorkerCause); 5] = [
        (
            StartStep::Pod,
            Seen {
                instance: counted(WorkerCause::NotOnline),
                ..seen(T0 + 9)
            },
            WorkerCause::NotOnline,
        ),
        (
            StartStep::Pod,
            Seen {
                instance: counted(WorkerCause::Storage),
                ..seen(T0 + 9)
            },
            WorkerCause::Storage,
        ),
        (
            StartStep::Clone,
            Seen {
                clone: Some(CloneSeen::BrokenOff("why".into())),
                ..seen(T0 + 9)
            },
            WorkerCause::CloneBrokenOff,
        ),
        (
            StartStep::Clone,
            Seen {
                instance: Some(InstanceSeen::Absent),
                ..seen(T0 + 9)
            },
            WorkerCause::Failed,
        ),
        (
            StartStep::Session,
            Seen {
                start: Some(StartSeen::Failed("why".into())),
                ..seen(T0 + 9)
            },
            WorkerCause::Failed,
        ),
    ];
    for (at_step, seen, cause) in causes {
        for before in 0..3 {
            let failed = run(&at(at_step, before), &seen);
            assert_eq!(failed.record.attempts, before + 1, "{cause:?}");
            assert_eq!(failed.record.cause.as_deref(), Some(cause.key()));
            assert_eq!(failed.record.online_at, None);
            assert_eq!(
                failed.record.instance.as_deref(),
                Some("i1"),
                "it is removed and seen gone first"
            );
            assert_eq!(failed.effects, [Effect::Remove("i1".into())]);
            if before < 2 {
                assert_eq!(failed.record.state, WorkerState::Starting);
                assert_eq!((failed.record.step, failed.change), (None, None));
            } else {
                assert_eq!(failed.record.state, WorkerState::Releasing);
                assert_eq!(failed.change, Some(Change::NoWorker(NoWorker::Failed)));
            }
        }
    }
}

#[test]
fn the_next_instance_is_made_only_after_the_last_one_is_gone_and_revoked() {
    let between = WorkerRecord {
        step: None,
        ..at(StartStep::Pod, 1)
    };
    let ready = |instance, revoked| Seen {
        template: TemplateSeen::Ready,
        instance,
        revoked,
        ..seen(T0 + 9)
    };
    let there = run(&between, &ready(Some(InstanceSeen::Starting), false));
    assert_eq!(there.effects, [Effect::Remove("i1".into())]);
    // It could not be read: nothing is decided.
    assert_eq!(run(&between, &ready(None, false)).effects, []);
    let gone = run(&between, &ready(Some(InstanceSeen::Absent), false));
    assert_eq!(gone.effects, [Effect::Revoke("i1".into())]);
    assert_eq!(gone.record.instance.as_deref(), Some("i1"));
    let next = run(&between, &ready(Some(InstanceSeen::Absent), true));
    assert_eq!(next.record.instance.as_deref(), Some("i-next"));
    assert_eq!(next.record.attempts, 1);
    assert_eq!(next.effects, [Effect::MakeInstance("i-next".into())]);
}

#[test]
fn a_hold_ends_a_next_attempt_without_quiet_time_and_leaves_a_first_one_alone() {
    let held = Seen {
        template: TemplateSeen::Ready,
        hold: true,
        ..seen(T0)
    };
    assert_eq!(run(&accepted(), &held).change, None);
    let next = run(
        &WorkerRecord {
            attempts: 1,
            ..accepted()
        },
        &held,
    );
    assert_eq!(next.record.state, WorkerState::Releasing);
    assert_eq!(next.record.attempts, 1);
    assert_eq!(
        next.change,
        Some(Change::NoWorker(NoWorker::NoRoom { quiet: false }))
    );
    assert_eq!(next.effects, []);
}

#[test]
fn room_is_waited_for_and_its_lack_is_no_failed_attempt() {
    let pod = at(StartStep::Pod, 1);
    let waits = run(
        &pod,
        &Seen {
            instance: Some(InstanceSeen::Waiting(
                WorkerCause::NoNode,
                Some("0/1 nodes".into()),
            )),
            ..seen(T0 + 9)
        },
    );
    assert_eq!(waits.record.state, WorkerState::Starting);
    assert_eq!(waits.record.attempts, 1);
    assert_eq!(
        waits.record.cause.as_deref(),
        Some(WorkerCause::NoNode.key())
    );
    assert_eq!((waits.change, waits.effects), (None, vec![]));
    // It was placed: the wait is over, so its cause is not shown any longer.
    let placed = run(
        &waits.record,
        &Seen {
            instance: Some(InstanceSeen::Starting),
            ..seen(T0 + 10)
        },
    );
    assert_eq!(placed.record.cause, None);

    let ended = run(
        &waits.record,
        &Seen {
            instance: Some(InstanceSeen::Failed(Failure::NoRoom(
                WorkerCause::Quota,
                Some("exceeded quota".into()),
            ))),
            ..seen(T0 + 129)
        },
    );
    assert_eq!(ended.record.state, WorkerState::Releasing);
    assert_eq!(ended.record.attempts, 1);
    assert_eq!(
        ended.record.cause.as_deref(),
        Some(WorkerCause::Quota.key())
    );
    assert_eq!(
        ended.change,
        Some(Change::NoWorker(NoWorker::NoRoom { quiet: true }))
    );
    assert_eq!(ended.effects, [Effect::Remove("i1".into())]);
}

#[test]
fn a_listener_that_is_away_and_an_interrupted_start_resume_the_same_instance() {
    for (failure, cause) in [
        (
            Failure::ListenerNotRunning,
            Some(WorkerCause::ListenerNotRunning.key()),
        ),
        (Failure::Interrupted, None),
    ] {
        let resumed = run(
            &at(StartStep::Pod, 2),
            &Seen {
                instance: Some(InstanceSeen::Failed(failure)),
                ..seen(T0 + 9)
            },
        );
        assert_eq!(resumed.record.attempts, 2);
        assert_eq!(resumed.record.state, WorkerState::Starting);
        assert_eq!(resumed.record.cause.as_deref(), cause);
        assert_eq!(resumed.effects, [Effect::ResumeInstance("i1".into())]);
    }
}

#[test]
fn a_refused_or_empty_repository_ends_the_start_at_once() {
    for (clone, cause) in [
        (
            CloneSeen::Refused("no access".into()),
            WorkerCause::CloneRefused,
        ),
        (
            CloneSeen::Empty("no commit".into()),
            WorkerCause::RepositoryEmpty,
        ),
    ] {
        let ended = run(
            &at(StartStep::Clone, 0),
            &Seen {
                clone: Some(clone),
                linked: Some(true),
                ..seen(T0 + 9)
            },
        );
        assert_eq!(ended.record.state, WorkerState::Releasing);
        assert_eq!(ended.record.attempts, 0);
        assert_eq!(ended.record.cause.as_deref(), Some(cause.key()));
        assert_eq!(ended.change, Some(Change::NoWorker(NoWorker::Failed)));
    }
}

#[test]
fn a_start_of_a_removed_coordinator_is_cancelled_at_every_step() {
    let steps = [
        accepted(),
        at(StartStep::Pod, 0),
        at(StartStep::Clone, 1),
        at(StartStep::Workspace, 2),
        at(StartStep::Session, 0),
    ];
    for record in steps {
        let gone = run(
            &record,
            &Seen {
                coordinator_removed: true,
                start: Some(StartSeen::Runs),
                ..seen(T0 + 9)
            },
        );
        assert_eq!(gone.record.state, WorkerState::Releasing);
        assert_eq!(gone.record.over, Some(Over::Removed));
        assert_eq!(gone.record.over_at, Some(T0 + 9));
        assert_eq!(gone.change, Some(Change::NoWorker(NoWorker::Cancelled)));
    }
}

#[test]
fn a_closed_unit_ends_its_session_after_the_turn_and_only_then_is_checked() {
    let running = in_state(WorkerState::Running);
    let over = run(
        &running,
        &Seen {
            unit_closed: true,
            linked: Some(true),
            session: Some(SessionSeen::InTurn),
            ..seen(T0 + 50)
        },
    );
    assert_eq!(over.record.state, WorkerState::Checking);
    assert_eq!(over.record.over, Some(Over::Closed));
    assert_eq!(over.record.over_at, Some(T0 + 50));

    let with = |session, now, unsaved| Seen {
        linked: Some(true),
        session: Some(session),
        unsaved,
        ..seen(now)
    };
    let record = over.record;
    let in_turn = run(&record, &with(SessionSeen::InTurn, T0 + 649, None));
    assert_eq!(in_turn.effects, []);
    for stops in [
        with(SessionSeen::InTurn, T0 + 650, None),
        with(SessionSeen::Idle, T0 + 51, None),
        // What was read while the session lived is no reason to release.
        with(SessionSeen::Idle, T0 + 51, Some(UnsavedSeen::Nothing)),
    ] {
        let stopped = run(&record, &stops);
        assert_eq!(stopped.effects, [Effect::EndSession]);
        assert_eq!(stopped.record.state, WorkerState::Checking);
    }
    let ended = run(&record, &with(SessionSeen::Ended, T0 + 52, None));
    assert_eq!(ended.effects, [Effect::Check]);
    let empty = run(
        &record,
        &with(SessionSeen::Ended, T0 + 53, Some(UnsavedSeen::Nothing)),
    );
    assert_eq!(empty.record.state, WorkerState::Releasing);
    assert_eq!(empty.change, None);
    assert_eq!(empty.effects, [Effect::Remove("i1".into())]);
    let left = run(
        &record,
        &with(
            SessionSeen::Ended,
            T0 + 53,
            Some(UnsavedSeen::Left("{}".into())),
        ),
    );
    assert_eq!(left.record.state, WorkerState::Kept);
    assert_eq!(left.record.unsaved.as_deref(), Some("{}"));
    assert_eq!(left.record.checked_at, Some(T0 + 53));
    assert_eq!(left.change, Some(Change::Kept));
}

#[test]
fn a_deleted_worktree_waits_for_no_turn_and_an_offline_worker_is_kept() {
    let deleted = WorkerRecord {
        over: Some(Over::Deleted),
        ..in_state(WorkerState::Checking)
    };
    let turn = Seen {
        linked: Some(true),
        session: Some(SessionSeen::InTurn),
        ..seen(T0 + 1)
    };
    assert_eq!(run(&deleted, &turn).effects, [Effect::EndSession]);
    let unread = |at| Seen {
        linked: Some(false),
        unsaved: Some(UnsavedSeen::Unknown("offline".into())),
        ..seen(at)
    };
    let first = run(&deleted, &unread(T0 + 1));
    assert_eq!(first.record.state, WorkerState::Checking);
    let offline = run(&first.record, &unread(T0 + 61));
    assert_eq!(offline.record.state, WorkerState::Kept);
    assert_eq!(offline.change, Some(Change::Kept));
    // Whether it is linked could not be told: nothing is decided.
    let unknown = run(&deleted, &seen(T0 + 1));
    assert_eq!((unknown.record, unknown.effects), (deleted, vec![]));
}

#[test]
fn a_kept_pod_is_checked_twice_before_it_is_released() {
    // Somebody runs its session; one that nobody asked for gives its pod back (#2968).
    let kept = WorkerRecord {
        unsaved: Some("{}".into()),
        checked_at: Some(T0),
        by_hand: true,
        active_at: Some(T0),
        ..in_state(WorkerState::Kept)
    };
    let look = |session, now, unsaved| Seen {
        linked: Some(true),
        session: Some(session),
        unsaved,
        ..seen(now)
    };
    assert_eq!(
        run(&kept, &look(SessionSeen::Ended, T0 + 29, None)).effects,
        []
    );
    assert_eq!(
        run(&kept, &look(SessionSeen::Ended, T0 + 30, None)).effects,
        [Effect::Check]
    );
    let turn_end = Seen {
        turn_ended: true,
        ..look(SessionSeen::Idle, T0 + 3, None)
    };
    assert_eq!(run(&kept, &turn_end).effects, [Effect::Check]);
    assert_eq!(
        run(
            &kept,
            &Seen {
                linked: Some(false),
                ..turn_end
            }
        )
        .effects,
        []
    );

    let nothing = Some(UnsavedSeen::Nothing);
    let in_turn = run(&kept, &look(SessionSeen::InTurn, T0 + 31, nothing.clone()));
    assert_eq!(in_turn.effects, []);
    assert_eq!(in_turn.record.state, WorkerState::Kept);

    let idle = run(&kept, &look(SessionSeen::Idle, T0 + 31, nothing.clone()));
    assert_eq!(idle.record.state, WorkerState::Kept);
    assert_eq!(idle.record.unsaved, None);
    assert_eq!(idle.effects, [Effect::EndSession]);
    let second = run(&idle.record, &look(SessionSeen::Ended, T0 + 33, None));
    assert_eq!(second.effects, [Effect::Check], "at once, not after 30 s");
    // The user's session wrote a file between the two: it stays, without a second message.
    let wrote = run(
        &second.record,
        &look(
            SessionSeen::Ended,
            T0 + 34,
            Some(UnsavedSeen::Left("[1]".into())),
        ),
    );
    assert_eq!(wrote.record.state, WorkerState::Kept);
    assert_eq!(wrote.record.unsaved.as_deref(), Some("[1]"));
    assert_eq!(wrote.change, None);
    let saved = run(&second.record, &look(SessionSeen::Ended, T0 + 34, nothing));
    assert_eq!(saved.record.state, WorkerState::Releasing);
}

#[test]
fn a_release_ends_only_when_the_instance_is_gone_and_revoked() {
    let releasing = in_state(WorkerState::Releasing);
    let look = |instance, revoked| Seen {
        instance,
        revoked,
        ..seen(T0 + 60)
    };
    for there in [
        InstanceSeen::Running,
        InstanceSeen::Starting,
        InstanceSeen::Failed(Failure::ListenerNotRunning),
    ] {
        let again = run(&releasing, &look(Some(there), false));
        assert_eq!(again.effects, [Effect::Remove("i1".into())]);
        assert_eq!(again.change, None);
    }
    assert_eq!(run(&releasing, &look(None, true)).effects, []);
    let gone = run(&releasing, &look(Some(InstanceSeen::Absent), false));
    assert_eq!(gone.effects, [Effect::Revoke("i1".into())]);
    let done = run(&releasing, &look(Some(InstanceSeen::Absent), true));
    assert_eq!(done.change, Some(Change::Released));
    let never_made = WorkerRecord {
        instance: None,
        ..releasing
    };
    assert_eq!(
        run(&never_made, &seen(T0)).change,
        Some(Change::Released),
        "nothing was made, so nothing is left"
    );
}

#[test]
fn writing_an_end_wins_over_any_state_but_a_release() {
    for state in [
        WorkerState::Starting,
        WorkerState::Running,
        WorkerState::Checking,
        WorkerState::Kept,
    ] {
        let record = in_state(state);
        let deleted = record.ended(Ended::Deleted, T0 + 7);
        for confirmed in [
            Ended::Discarded { by: "jaro".into() },
            Ended::Removed { by: "jaro".into() },
        ] {
            let gone = record.ended(confirmed, T0 + 7).unwrap();
            assert_eq!(gone.state, WorkerState::Releasing);
            assert_eq!(gone.confirmed_by.as_deref(), Some("jaro"));
        }
        let want = match state {
            WorkerState::Starting => WorkerState::Releasing,
            WorkerState::Kept => WorkerState::Kept,
            _ => WorkerState::Checking,
        };
        assert_eq!(deleted.unwrap().state, want);
    }
    let releasing = in_state(WorkerState::Releasing);
    assert_eq!(releasing.ended(Ended::Deleted, T0), None);
    assert_eq!(releasing.ended(Ended::Removed { by: "a".into() }, T0), None);
}

#[test]
fn every_stored_text_reads_back() {
    for state in [
        WorkerState::Starting,
        WorkerState::Running,
        WorkerState::Checking,
        WorkerState::Unreachable,
        WorkerState::Kept,
        WorkerState::Releasing,
    ] {
        assert_eq!(WorkerState::parse(state.as_str()), Some(state));
    }
    for step in [
        StartStep::Pod,
        StartStep::Clone,
        StartStep::Workspace,
        StartStep::Session,
    ] {
        assert_eq!(StartStep::parse(step.as_str()), Some(step));
    }
    for over in [Over::Closed, Over::Deleted, Over::Removed] {
        assert_eq!(Over::parse(over.as_str()), Some(over));
    }
    assert_eq!(WorkerCause::NotOnline.key(), "worker.pod.not_online");
    assert_eq!(WorkerCause::Unreachable.key(), "worker.pod.unreachable");
    assert_eq!(WorkerCause::Lost.key(), "worker.pod.lost");
}

fn away(now: i64) -> Seen {
    Seen {
        instance: Some(InstanceSeen::Running),
        linked: Some(false),
        ..seen(now)
    }
}

fn linked(session: Option<SessionSeen>, now: i64) -> Seen {
    Seen {
        instance: Some(InstanceSeen::Running),
        linked: Some(true),
        session,
        ..seen(now)
    }
}

fn unreachable() -> WorkerRecord {
    WorkerRecord {
        unlinked_since: Some(T0 + 100),
        online_at: None,
        cause: Some(WorkerCause::Unreachable.key().into()),
        ..in_state(WorkerState::Unreachable)
    }
}

#[test]
fn a_restart_within_the_relink_bound_changes_nothing_but_the_clock() {
    let running = in_state(WorkerState::Running);
    let down = run(&running, &away(T0 + 100));
    assert_eq!(down.record.state, WorkerState::Running);
    assert_eq!(down.record.unlinked_since, Some(T0 + 100));
    assert_eq!((down.change, down.effects), (None, vec![]));
    let still = run(&down.record, &away(T0 + 279));
    assert_eq!((&still.record, still.change), (&down.record, None));

    let back = run(&still.record, &linked(Some(SessionSeen::InTurn), T0 + 279));
    assert_eq!(back.record.state, WorkerState::Running);
    assert_eq!(back.record.unlinked_since, None);
    assert_eq!(back.record.attempts, 0);
    assert_eq!((back.change, back.effects), (None, vec![]));
}

#[test]
fn a_worker_that_stays_away_is_unreachable_once_and_never_lost_for_it() {
    let down = WorkerRecord {
        unlinked_since: Some(T0 + 100),
        ..in_state(WorkerState::Running)
    };
    let away_with = |instance, now| Seen {
        instance: Some(instance),
        ..away(now)
    };
    for instance in [
        InstanceSeen::Running,
        InstanceSeen::Starting,
        InstanceSeen::Waiting(WorkerCause::NoNode, None),
        InstanceSeen::Failed(Failure::Counted(WorkerCause::Failed, None)),
    ] {
        let gone = run(&down, &away_with(instance.clone(), T0 + 280));
        assert_eq!(gone.record.state, WorkerState::Unreachable);
        assert_eq!(gone.record.unlinked_since, Some(T0 + 100));
        assert_eq!(
            gone.record.cause.as_deref(),
            Some(WorkerCause::Unreachable.key())
        );
        assert_eq!(gone.record.over, None);
        assert_eq!(gone.change, Some(Change::Unreachable));
        assert_eq!(gone.effects, [], "its pod and volume stay");
        let days = run(&gone.record, &away_with(instance, T0 + 1_000_000));
        assert_eq!(days.record, gone.record);
        assert_eq!((days.change, days.effects), (None, vec![]));
    }
}

#[test]
fn the_relink_bound_is_the_installations() {
    let down = WorkerRecord {
        unlinked_since: Some(T0),
        ..in_state(WorkerState::Running)
    };
    let bounds = Bounds {
        relink: 900,
        ..Bounds::default()
    };
    assert_eq!(step(&down, &away(T0 + 899), &bounds).change, None);
    assert_eq!(
        step(&down, &away(T0 + 900), &bounds).change,
        Some(Change::Unreachable)
    );
}

#[test]
fn a_restarted_orchestrator_gives_the_whole_bound_again() {
    let down = WorkerRecord {
        unlinked_since: Some(T0),
        ..in_state(WorkerState::Running)
    };
    let first = run(
        &down,
        &Seen {
            first_look: true,
            ..away(T0 + 5_000)
        },
    );
    assert_eq!(first.record.state, WorkerState::Running);
    assert_eq!(first.record.unlinked_since, Some(T0 + 5_000));
    assert_eq!(first.change, None);
    // One that was told as unreachable keeps the time that is in the key of its message.
    let told = run(
        &unreachable(),
        &Seen {
            first_look: true,
            ..away(T0 + 5_000)
        },
    );
    assert_eq!(told.record, unreachable());
}

#[test]
fn a_worker_is_back_when_its_session_is_there_and_not_before() {
    let link = run(&unreachable(), &linked(Some(SessionSeen::Ended), T0 + 900));
    assert_eq!(link.record.state, WorkerState::Unreachable);
    assert_eq!(link.record.online_at, Some(T0 + 900));
    assert_eq!((link.change, link.effects), (None, vec![]));
    // The sessions could not be told: nothing is decided.
    let unknown = run(&link.record, &linked(None, T0 + 2_000));
    assert_eq!((&unknown.record, unknown.change), (&link.record, None));

    for session in [SessionSeen::Idle, SessionSeen::InTurn] {
        let back = run(&link.record, &linked(Some(session), T0 + 905));
        assert_eq!(back.record.state, WorkerState::Running);
        assert_eq!(back.record.unlinked_since, None);
        assert_eq!(back.record.cause, None);
        assert_eq!(back.record.attempts, 0);
        assert_eq!(back.change, Some(Change::Back { resumed: true }));
        assert_eq!(back.effects, []);
    }
    // A unit that is parked has no session to wait for.
    let parked = Seen {
        at_rest: true,
        ..linked(Some(SessionSeen::Ended), T0 + 900)
    };
    assert_eq!(
        run(&unreachable(), &parked).change,
        Some(Change::Back { resumed: true })
    );
    // A session that does not come back is not the pod's matter: the worker can be reached.
    let waited = run(&link.record, &linked(Some(SessionSeen::Ended), T0 + 960));
    assert_eq!(waited.change, Some(Change::Back { resumed: false }));
}

#[test]
fn a_daemon_that_links_and_drops_again_is_still_away_since_the_first_time() {
    let down = WorkerRecord {
        unlinked_since: Some(T0 + 100),
        online_at: None,
        ..in_state(WorkerState::Running)
    };
    let link = run(&down, &linked(Some(SessionSeen::Ended), T0 + 270));
    assert_eq!(link.record.online_at, Some(T0 + 270));
    let resuming = run(&link.record, &linked(Some(SessionSeen::Ended), T0 + 290));
    assert_eq!(resuming.change, None, "it is linked: it gets its time");
    let dropped = run(&link.record, &away(T0 + 280));
    assert_eq!(dropped.change, Some(Change::Unreachable));
    assert_eq!(dropped.record.unlinked_since, Some(T0 + 100));
    assert_eq!(dropped.record.online_at, None);
    // A daemon that is linked and never tells its sessions cannot be reached either.
    let mute = run(&link.record, &linked(None, T0 + 270 + 180));
    assert_eq!(mute.change, Some(Change::Unreachable));
}

#[test]
fn a_worker_whose_instance_is_gone_is_lost_once_and_released_unchecked() {
    for record in [
        in_state(WorkerState::Running),
        WorkerRecord {
            briefed: false,
            unlinked_since: Some(T0 + 100),
            ..in_state(WorkerState::Running)
        },
        unreachable(),
    ] {
        let gone = Seen {
            instance: Some(InstanceSeen::Absent),
            ..away(T0 + 101)
        };
        let lost = run(&record, &gone);
        assert_eq!(lost.record.state, WorkerState::Releasing);
        assert_eq!(lost.record.over, None, "its unit was not closed");
        assert_eq!(lost.record.cause.as_deref(), Some(WorkerCause::Lost.key()));
        assert_eq!(lost.change, Some(Change::Lost));
        assert_eq!(lost.effects, [Effect::Remove("i1".into())]);
        assert_eq!(run(&lost.record, &gone).change, None);
        assert!(lost.record.is_lost(), "its unit is stopped for it");
    }
}

#[test]
fn a_pod_that_is_gone_after_its_unit_was_over_is_released_without_a_message() {
    for state in [WorkerState::Checking, WorkerState::Kept] {
        let gone = run(
            &in_state(state),
            &Seen {
                instance: Some(InstanceSeen::Absent),
                ..away(T0 + 9)
            },
        );
        assert_eq!(gone.record.state, WorkerState::Releasing, "{state:?}");
        assert_eq!(gone.record.cause.as_deref(), Some(WorkerCause::Lost.key()));
        assert_eq!(gone.change, None);
        assert!(
            !gone.record.is_lost(),
            "its unit was over before: {state:?}"
        );
        assert_eq!(gone.effects, [Effect::Remove("i1".into())]);
    }
}

#[test]
fn an_unreachable_worker_that_is_closed_is_checked_and_a_discarded_one_is_lost() {
    let closed = run(
        &unreachable(),
        &Seen {
            unit_closed: true,
            ..away(T0 + 300)
        },
    );
    assert_eq!(closed.record.state, WorkerState::Checking);
    assert_eq!(closed.record.over, Some(Over::Closed));
    assert_eq!(closed.record.cause, None);

    let deleted = unreachable().ended(Ended::Deleted, T0 + 300).unwrap();
    assert_eq!(deleted.state, WorkerState::Checking);
    assert_eq!(deleted.cause, None);
    let discard = Ended::Discarded { by: "jaro".into() };
    let discarded = unreachable().ended(discard.clone(), T0 + 300).unwrap();
    assert_eq!(discarded.state, WorkerState::Releasing);
    assert_eq!(discarded.over, None);
    assert_eq!(discarded.cause.as_deref(), Some(WorkerCause::Lost.key()));
    let kept = in_state(WorkerState::Kept).ended(discard, T0).unwrap();
    assert_eq!(kept.cause, None, "its unit was over: it is no loss");
}

/// #2956 FR-016: a pod that got a node frees one when it goes, whether its daemon links or not.
#[test]
fn a_pod_is_on_a_node_from_its_place_until_it_waits_again_or_its_attempt_is_gone() {
    let pod = at(StartStep::Pod, 0);
    let look = |record: &WorkerRecord, instance: InstanceSeen| {
        run(
            record,
            &Seen {
                instance: Some(instance),
                ..seen(T0 + 5)
            },
        )
        .record
    };
    assert!(!look(&pod, InstanceSeen::Starting).on_node);
    let placed = look(&pod, InstanceSeen::Placed);
    assert!(placed.on_node);
    assert!(look(&pod, InstanceSeen::Running).on_node, "before it links");
    // The scheduler had not looked yet.
    let waits = InstanceSeen::Waiting(WorkerCause::NoNode, None);
    assert!(!look(&placed, waits).on_node);
    let none = Failure::NoRoom(WorkerCause::NoNode, None);
    let ended = look(&placed, InstanceSeen::Failed(none));
    assert_eq!(
        (ended.state, ended.on_node),
        (WorkerState::Releasing, false)
    );
    let failed = look(&placed, counted(WorkerCause::Image).unwrap());
    assert!(failed.on_node, "it is not gone yet");
    let gone = Seen {
        instance: Some(InstanceSeen::Absent),
        revoked: true,
        template: TemplateSeen::Ready,
        ..seen(T0 + 9)
    };
    let next = run(&failed, &gone).record;
    assert_eq!(
        (next.instance.as_deref(), next.on_node),
        (Some("i-next"), false)
    );
}
