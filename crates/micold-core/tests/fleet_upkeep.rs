//! #3074: what the orchestrator does by itself for the daemons, one case per row of data-model.md
//! *Terms the step computes* and *Rules*.

use std::collections::BTreeSet;

use micold_core::fleet::provisioning::StateKind;
use micold_core::fleet::upkeep::{Effect, Listed, Seen, Upkeep, UserRow};

const DAY: u64 = 24 * 3600;
/// When the loop of a test starts.
const START: u64 = 1_800_000_000;

fn row(id: &str, state: StateKind) -> UserRow {
    UserRow {
        id: id.to_owned(),
        state,
        cause: None,
        attempt: 1,
        by_orchestrator: true,
        created_at: START - DAY,
        updated_at: START - DAY,
        revoked: false,
        emptied: false,
    }
}

fn failed(id: &str, cause: &str) -> UserRow {
    UserRow {
        cause: Some(cause.to_owned()),
        ..row(id, StateKind::Failed)
    }
}

/// A daemon the orchestrator made, last seen a minute before the start and not linked.
fn listed(id: &str) -> Listed {
    Listed {
        id: id.to_owned(),
        last_seen: START - 60,
        linked: false,
        self_run: false,
        revoked: false,
        supported: true,
    }
}

fn self_run(id: &str) -> Listed {
    Listed {
        self_run: true,
        ..listed(id)
    }
}

/// A look `after` seconds past the start of the loop.
fn at(after: u64, listed: &[Listed], rows: &[UserRow]) -> Seen {
    Seen {
        now: START + after,
        offered: true,
        listed: listed.to_vec(),
        rows: rows.to_vec(),
        owned: Some(BTreeSet::new()),
    }
}

/// The effects of the first look, `after` seconds past the start.
fn step(after: u64, listed: &[Listed], rows: &[UserRow]) -> Vec<Effect> {
    Upkeep::new(START).step(&at(after, listed, rows))
}

fn start(id: &str) -> Vec<Effect> {
    vec![Effect::Start { id: id.to_owned() }]
}

fn forget(id: &str) -> Vec<Effect> {
    vec![Effect::Forget { id: id.to_owned() }]
}

#[test]
fn with_no_users_daemon_one_is_made_at_once() {
    assert_eq!(step(0, &[], &[]), [Effect::Make], "a fresh install");
    let of_a_coordinator = Listed {
        linked: true,
        ..listed("prov-c")
    };
    assert_eq!(
        step(0, &[of_a_coordinator], &[]),
        [Effect::Make],
        "a coordinator's daemon is no user's daemon"
    );
}

#[test]
fn nothing_is_made_or_started_where_daemons_cannot_be_made() {
    for rows in [vec![], vec![failed("prov-a", "image_pull")]] {
        let seen = Seen {
            offered: false,
            ..at(3600, &[], &rows)
        };
        assert_eq!(Upkeep::new(START).step(&seen), [], "{rows:?}");
    }
}

#[test]
fn a_daemon_that_can_never_link_again_does_not_count_and_is_not_started() {
    let revoked = UserRow {
        revoked: true,
        ..failed("prov-a", "link_timeout")
    };
    let emptied = UserRow {
        emptied: true,
        ..row("prov-a", StateKind::Running)
    };
    for lost in [revoked, emptied, failed("prov-a", "volume_replaced")] {
        let seen = at(3600, &[], std::slice::from_ref(&lost));
        assert_eq!(seen.lost(), BTreeSet::from(["prov-a".to_owned()]));
        let effects = Upkeep::new(START).step(&seen);
        assert_eq!(effects, [Effect::Make], "{lost:?}");
    }
    let fine = at(3600, &[], &[failed("prov-a", "link_timeout")]);
    assert_eq!(fine.lost(), BTreeSet::new());
}

#[test]
fn a_users_daemon_in_any_state_is_enough() {
    for state in [
        StateKind::Stopped,
        StateKind::Starting,
        StateKind::Running,
        StateKind::Stopping,
        StateKind::VersionMismatch,
        StateKind::Removing,
    ] {
        assert_eq!(step(3600, &[], &[row("prov-a", state)]), [], "{state:?}");
    }
}

#[test]
fn a_self_run_daemon_counts_until_it_is_stale_revoked_or_of_a_removed_runtime() {
    // Its certificate expired days ago; the loop does not ask for that.
    let away = Listed {
        last_seen: START - 10 * DAY,
        ..self_run("box")
    };
    assert_eq!(step(2 * 3600, &[away], &[]), []);
    let revoked = Listed {
        revoked: true,
        ..self_run("box")
    };
    let removed_runtime = Listed {
        supported: false,
        ..self_run("box")
    };
    for gone in [revoked, removed_runtime] {
        assert_eq!(step(0, std::slice::from_ref(&gone), &[]), [Effect::Make]);
    }
    let stale = Listed {
        last_seen: START - 31 * DAY,
        ..self_run("box")
    };
    assert_eq!(
        step(3600, std::slice::from_ref(&stale), &[]),
        [
            Effect::Make,
            Effect::Forget {
                id: "box".to_owned()
            }
        ]
    );
    assert_eq!(
        step(3599, &[stale], &[]),
        [],
        "none is stale in the first hour"
    );
}

#[test]
fn a_failed_start_is_tried_again_whoever_added_the_daemon() {
    let mut by_a_person = failed("prov-a", "link_timeout");
    by_a_person.by_orchestrator = false;
    assert_eq!(step(60, &[], &[by_a_person]), start("prov-a"));
    assert_eq!(
        step(60, &[], &[failed("prov-a", "interrupted")]),
        start("prov-a")
    );
}

#[test]
fn what_a_person_stopped_or_never_started_is_left_alone() {
    let mut added = row("prov-a", StateKind::Stopped);
    added.attempt = 0;
    added.by_orchestrator = false;
    for held in [
        failed("prov-a", "cancelled"),
        failed("prov-a", "stop_failed"),
        row("prov-a", StateKind::Stopped),
        added,
    ] {
        assert_eq!(step(7200, &[], std::slice::from_ref(&held)), [], "{held:?}");
    }
}

#[test]
fn one_the_orchestrator_made_and_never_started_is_started_at_once() {
    let mut made = row("prov-a", StateKind::Stopped);
    made.attempt = 0;
    assert_eq!(step(0, &[], &[made]), start("prov-a"));
}

#[test]
fn of_several_the_one_last_seen_is_tried_then_the_one_created_last() {
    let (a, b) = (failed("prov-a", "internal"), failed("prov-b", "internal"));
    let seen_later = Listed {
        last_seen: START - 30,
        ..listed("prov-a")
    };
    let both = [seen_later, listed("prov-b")];
    assert_eq!(step(60, &both, &[a.clone(), b.clone()]), start("prov-a"));
    assert_eq!(
        step(60, &both[1..], &[a.clone(), b.clone()]),
        start("prov-b")
    );
    let newer = UserRow {
        created_at: a.created_at + 1,
        ..a
    };
    assert_eq!(step(60, &[], &[newer, b]), start("prov-a"));
}

#[test]
fn none_is_started_while_another_users_daemon_is_up() {
    let down = failed("prov-a", "internal");
    for state in [
        StateKind::Starting,
        StateKind::Running,
        StateKind::Stopping,
        StateKind::VersionMismatch,
    ] {
        let rows = [down.clone(), row("prov-b", state)];
        assert_eq!(step(60, &[], &rows), [], "{state:?}");
    }
    let linked = Listed {
        linked: true,
        ..self_run("box")
    };
    assert_eq!(step(60, &[linked], std::slice::from_ref(&down)), []);
    // One that is lost, away, or a coordinator's, helps nobody.
    let emptied = UserRow {
        emptied: true,
        ..row("prov-b", StateKind::Running)
    };
    assert_eq!(step(60, &[], &[down.clone(), emptied]), start("prov-a"));
    let of_a_coordinator = Listed {
        linked: true,
        ..listed("prov-c")
    };
    let others = [self_run("box"), of_a_coordinator];
    assert_eq!(step(60, &others, &[down]), start("prov-a"));
}

#[test]
fn a_linked_daemon_whose_row_still_says_failed_is_not_started() {
    let linked = Listed {
        linked: true,
        ..listed("prov-a")
    };
    assert_eq!(step(60, &[linked], &[failed("prov-a", "link_timeout")]), []);
}

#[test]
fn nothing_tried_before_is_started_in_the_first_minute() {
    let down = [failed("prov-a", "listener_not_running")];
    assert_eq!(step(59, &[], &down), []);
    assert_eq!(step(60, &[], &down), start("prov-a"));
}

/// The seconds from each failure to the next try of `prov-a`, `n` times.
fn pauses(upkeep: &mut Upkeep, from: u64, n: usize) -> (Vec<u64>, u64) {
    let mut found = Vec::new();
    let mut failed_at = from;
    for _ in 0..n {
        let mut down = failed("prov-a", "image_pull");
        down.updated_at = START + failed_at;
        let tried = (failed_at..failed_at + 3600)
            .find(|after| {
                upkeep.step(&at(*after, &[], std::slice::from_ref(&down))) == start("prov-a")
            })
            .expect("a try within the hour");
        found.push(tried - failed_at);
        // The try takes a while and fails.
        failed_at = tried + 40;
    }
    (found, failed_at)
}

#[test]
fn the_pauses_double_from_15_seconds_to_15_minutes_and_start_again_after_it_ran() {
    let mut upkeep = Upkeep::new(START);
    let (found, now) = pauses(&mut upkeep, 100, 8);
    assert_eq!(found, [15, 30, 60, 120, 240, 480, 900, 900]);
    upkeep.step(&at(now, &[], &[row("prov-a", StateKind::Running)]));
    let (again, now) = pauses(&mut upkeep, now + 10, 2);
    assert_eq!(again, [15, 30], "after it ran");
    upkeep.step(&at(now, &[], &[row("prov-b", StateKind::Running)]));
    assert_eq!(
        pauses(&mut upkeep, now + 10, 2).0,
        [15, 30],
        "after its row went"
    );
}

#[test]
fn a_daemon_unseen_for_30_days_is_forgotten() {
    let hour = 3600;
    let last_seen = |secs| Listed {
        last_seen: START + hour - secs,
        ..self_run("box")
    };
    let user = [row("prov-u", StateKind::Running)];
    assert_eq!(step(hour, &[last_seen(30 * DAY)], &user), forget("box"));
    assert_eq!(step(hour, &[last_seen(30 * DAY - 1)], &user), []);
    assert_eq!(step(hour, &[last_seen(29 * DAY)], &user), []);
    assert_eq!(
        step(hour - 1, &[last_seen(90 * DAY)], &user),
        [],
        "not in the first hour"
    );
}

#[test]
fn a_time_in_the_future_or_none_is_not_stale() {
    let user = [row("prov-u", StateKind::Running)];
    for last_seen in [START + 90 * DAY, 0] {
        let odd = Listed {
            last_seen,
            ..self_run("box")
        };
        assert_eq!(step(DAY, &[odd], &user), [], "{last_seen}");
    }
}

#[test]
fn a_linked_or_a_coordinators_daemon_is_never_forgotten() {
    let user = [row("prov-u", StateKind::Running)];
    let old = Listed {
        last_seen: START - 60 * DAY,
        ..listed("prov-c")
    };
    let linked = Listed {
        linked: true,
        ..old.clone()
    };
    assert_eq!(step(DAY, &[linked], &user), []);
    let mut seen = at(DAY, std::slice::from_ref(&old), &user);
    seen.owned = Some(BTreeSet::from(["prov-c".to_owned()]));
    assert_eq!(Upkeep::new(START).step(&seen), []);
    seen.owned = None;
    assert_eq!(Upkeep::new(START).step(&seen), [], "not known who owns it");
    seen.owned = Some(BTreeSet::new());
    let upkeep = Upkeep::new(START);
    assert!(upkeep.is_stale(&old, seen.now), "worth asking who owns it");
    assert_eq!({ upkeep }.step(&seen), forget("prov-c"));
}

#[test]
fn a_users_daemon_the_orchestrator_made_exists_also_when_it_is_forgotten() {
    let old = Listed {
        last_seen: START - 60 * DAY,
        ..listed("prov-a")
    };
    let stopped = [row("prov-a", StateKind::Stopped)];
    assert_eq!(step(DAY, &[old], &stopped), forget("prov-a"));
    assert_eq!(step(DAY, &[], &stopped), [], "no other is made for it");
}
