//! #2915 T010 and T011: the `worker_pods` rows and the writes that one board transaction stores
//! beside the items, on SQLite and on PostgreSQL.

use std::collections::BTreeSet;
use std::sync::Arc;

use micold_core::access::audit::{AuditStore as _, NewAuditEntry};
use micold_core::coordination::board::Phase;
use micold_core::coordination::board::Pool;
use micold_core::coordination::coordinator::NewCoordinator;
use micold_core::coordination::coordinator_pod::{PodRecord, PodState};
use micold_core::coordination::last_size::{Choice, LastSize, Stage};
use micold_core::coordination::message::{MessageKind, MessageStore as _, NewMessage};
use micold_core::coordination::places::Refused;
use micold_core::coordination::queue::Enqueue;
use micold_core::coordination::unit::{CoordinatorId, NewUnit};
use micold_core::coordination::worker_place::PodAt;
use micold_core::coordination::worker_pod::{
    Accepted, Ended, Over, StartStep, WorkerRecord, WorkerState,
};
use micold_core::coordination::worker_resize::{Counted, Resize, Size};
use micold_core::fleet::record::TenantId;
use micold_core::fleet::store::{CoordinatorStore as _, UnitStore as _};
use micold_orchestrator::access::audit_store::SqlAuditStore;
use micold_orchestrator::coordination::beside_store::{Beside, LastStart};
use micold_orchestrator::coordination::board_store::Reads;
use micold_orchestrator::coordination::coordinator_runtime_store::SqlCoordinatorRuntimeStore;
use micold_orchestrator::coordination::coordinators_store::SqlCoordinatorStore;
use micold_orchestrator::coordination::host_room::Look;
use micold_orchestrator::coordination::messages_store::SqlMessageStore;
use micold_orchestrator::coordination::queue_store::SqlQueueStore;
use micold_orchestrator::coordination::units_store::SqlUnitStore;
use micold_orchestrator::coordination::worker_pods_store::{
    Cluster, Inserted, PodThen, PodWrite, SqlWorkerPodStore, TookPlace,
};
use micold_orchestrator::platform::store::StoreHandle;
use micold_orchestrator::workspaces::projects_store::{Reconcile, RowDelete, SqlProjectStore};

use crate::store_support::dialect_handles;

const PROJECT: &str = "github.com/acme/web";

/// The stores of one database, with a coordinator that runs and a registered project.
struct Rig {
    db: Arc<StoreHandle>,
    coordinator: String,
    pods: SqlWorkerPodStore,
    queue: SqlQueueStore,
    runtime: SqlCoordinatorRuntimeStore,
    projects: SqlProjectStore,
}

/// A last size with a choice, as a row holds it (#3079).
fn last_size() -> LastSize {
    let size = Size {
        memory_mib: 2048,
        request_mib: 1024,
        cpu_milli: 2000,
        cpu_request_milli: 500,
    };
    LastSize {
        size: Some(size),
        out_of_memory: true,
        waits_for: Some(size),
        choice: Some(Choice {
            by: "ada".into(),
            at: 219,
            size,
            in_force: size,
            counted: Counted {
                memory: true,
                cpu: false,
            },
            stage: Stage::HadRoom,
            flag_may_be_set: true,
            ended_at: None,
        }),
    }
}

fn each(check: impl Fn(&Rig)) {
    for (dialect, db, _keep) in dialect_handles() {
        println!("on {dialect}");
        let tenant = TenantId::default;
        let coordinator = SqlCoordinatorStore::new(Arc::clone(&db), tenant())
            .create(NewCoordinator::new("api", vec![]).unwrap(), "client:owner")
            .unwrap()
            .id
            .to_string();
        let rig = Rig {
            pods: SqlWorkerPodStore::new(Arc::clone(&db), tenant()),
            queue: SqlQueueStore::new(Arc::clone(&db), tenant()),
            runtime: SqlCoordinatorRuntimeStore::new(Arc::clone(&db), tenant()),
            projects: SqlProjectStore::new(Arc::clone(&db), tenant()),
            coordinator,
            db,
        };
        rig.coordinator_is(PodState::Running, Some("prov-c"));
        rig.projects.ensure(PROJECT, "d1", "/web").unwrap();
        check(&rig);
    }
}

impl Rig {
    fn coordinator_is(&self, state: PodState, instance: Option<&str>) {
        let row = PodRecord {
            state,
            instance: instance.map(str::to_owned),
            ..PodRecord::dedicated(&self.coordinator, 100)
        };
        self.runtime.put(&row).unwrap();
    }

    fn row(&self, unit: &str, task: Option<&str>) -> WorkerRecord {
        let start = Accepted {
            unit: unit.to_owned(),
            coordinator: self.coordinator.clone(),
            project: PROJECT.to_owned(),
            branch: format!("feat/{unit}"),
            worktree: unit.to_owned(),
            task: task.map(str::to_owned),
            start_id: format!("start-{unit}"),
            has_prompt: true,
            session: Default::default(),
        };
        WorkerRecord::accepted(start, 200)
    }

    fn insert(&self, unit: &str, limit: u32) -> Inserted {
        self.pods
            .insert(&self.row(unit, None), &places(limit))
            .unwrap()
    }

    /// A task in IMPLEMENT, as a claim leaves it.
    fn started_task(&self) -> String {
        let new = Enqueue {
            project: PROJECT,
            title: "one",
            brief: "do it",
            after: None,
        };
        let selection = [PROJECT.to_owned()];
        let task = self
            .queue
            .enqueue(&self.coordinator, new, &selection, 200)
            .unwrap()
            .unwrap()
            .task
            .id;
        self.queue
            .change(reads(200), |board| {
                board.enter(
                    &task,
                    Phase::Implement,
                    micold_core::coordination::board::MoveCause::Started,
                    200,
                );
            })
            .unwrap();
        task
    }

    fn messages(&self) -> Vec<String> {
        SqlMessageStore::new(Arc::clone(&self.db), TenantId::default())
            .list(&self.coordinator)
            .unwrap()
            .into_iter()
            .map(|(m, _)| m.message.request_id)
            .collect()
    }

    fn audits(&self) -> usize {
        SqlAuditStore::new(Arc::clone(&self.db), TenantId::default())
            .recent(50, None)
            .unwrap()
            .len()
    }

    fn units(&self) -> usize {
        SqlUnitStore::new(Arc::clone(&self.db), TenantId::default())
            .units()
            .unwrap()
            .len()
    }

    fn message(&self, request: &str) -> NewMessage {
        NewMessage {
            coordinator: self.coordinator.clone(),
            kind: MessageKind::Event,
            from_session: "orchestrator".into(),
            to_session: None,
            unit: None,
            request_id: request.to_owned(),
            reply_to: None,
            subject: "the worker started".into(),
            body: "{}".into(),
            options: Vec::new(),
            outcome: None,
            prs: Vec::new(),
            event_type: Some("worker_started".into()),
        }
    }

    /// Everything a started worker writes beside its item.
    fn started(&self, row: &WorkerRecord, task: &str) -> Beside {
        let unit = NewUnit::new(PROJECT, &row.worktree, "prov-1")
            .unwrap()
            .for_coordinator(CoordinatorId::new(&self.coordinator));
        Beside {
            pods: vec![PodWrite::Put {
                row: Box::new(WorkerRecord {
                    state: WorkerState::Running,
                    step: None,
                    running_since: Some(300),
                    ..row.clone()
                }),
                expected: WorkerState::Starting,
                instance: None,
                then: PodThen::default(),
            }],
            unit: Some((row.unit.clone(), unit)),
            link: Some((task.to_owned(), row.unit.clone())),
            messages: vec![self.message(&row.start_id)],
            audits: vec![
                NewAuditEntry::new(300, "client:owner", "worker.start", "u1", "").unwrap(),
            ],
            ..Beside::default()
        }
    }
}

fn places(limit: u32) -> Cluster {
    Cluster {
        limit,
        instances: BTreeSet::from(["micold-prov-c".to_owned()]),
    }
}

fn reads(now: i64) -> Reads<'static> {
    static NONE: std::sync::OnceLock<std::collections::BTreeMap<String, Vec<String>>> =
        std::sync::OnceLock::new();
    Reads {
        units: &[],
        selections: NONE.get_or_init(Default::default),
        registry: None,
        removed: None,
        lost: None,
        back: None,
        daemons: None,
        fresh: false,
        now,
    }
}

#[test]
fn a_row_reads_back_as_it_was_written() {
    each(|rig| {
        assert_eq!(rig.insert("u1", 4), Inserted::Done);
        assert_eq!(rig.pods.get("u1").unwrap(), Some(rig.row("u1", None)));
        let full = WorkerRecord {
            state: WorkerState::Starting,
            step: Some(StartStep::Clone),
            instance: Some("prov-1".into()),
            attempts: 2,
            cause: Some("worker.pod.clone_broken_off".into()),
            cause_detail: Some("it broke off".into()),
            online_at: Some(210),
            briefed: true,
            running_since: Some(211),
            unlinked_since: Some(212),
            over: Some(Over::Deleted),
            over_at: Some(213),
            confirmed_by: Some("ada".into()),
            unsaved: Some("{}".into()),
            checked_at: Some(214),
            resize: Resize::WaitingForRoom,
            resize_memory: Some("8Gi".into()),
            resize_cpu: Some("2".into()),
            pod: PodAt::Resuming,
            away_since: Some(216),
            active_at: Some(217),
            wanted_since: Some(218),
            by_hand: true,
            received: Some(vec!["api".into(), "web".into()]),
            last_size: Some(last_size()),
            updated_at: 215,
            ..rig.row("u1", None)
        };
        let put = Beside {
            pods: vec![PodWrite::Put {
                row: Box::new(full.clone()),
                expected: WorkerState::Starting,
                instance: None,
                then: PodThen::default(),
            }],
            ..Beside::default()
        };
        assert!(rig
            .queue
            .change_beside(reads(215), &put, |_| ())
            .unwrap()
            .is_some());
        assert_eq!(rig.pods.list().unwrap(), vec![full]);
    });
}

#[test]
fn two_starts_at_the_same_time_take_the_last_place_once() {
    each(|rig| {
        // One of three places is the coordinator's, whom the cluster and its record both name.
        assert_eq!(rig.insert("u1", 3), Inserted::Done);
        let got: Vec<Inserted> = std::thread::scope(|scope| {
            let tasks: Vec<_> = ["u2", "u3"]
                .map(|unit| scope.spawn(move || rig.insert(unit, 3)))
                .into_iter()
                .collect();
            tasks.into_iter().map(|t| t.join().unwrap()).collect()
        });
        let done = got.iter().filter(|i| **i == Inserted::Done).count();
        let full = Inserted::NoPlace(Refused::Full { limit: 3 });
        assert_eq!((done, got.contains(&full)), (1, true), "{got:?}");
        assert_eq!(rig.pods.list().unwrap().len(), 2);
    });
}

#[test]
fn a_waiting_coordinator_holds_the_free_places() {
    each(|rig| {
        rig.coordinator_is(PodState::Starting, None);
        assert_eq!(rig.insert("u1", 9), Inserted::NoPlace(Refused::Hold));
        // One that is replaced and not on a node yet does too.
        rig.coordinator_is(PodState::Recovering, Some("prov-c"));
        assert_eq!(rig.insert("u1", 9), Inserted::NoPlace(Refused::Hold));
        rig.coordinator_is(PodState::Running, Some("prov-c"));
        assert_eq!(rig.insert("u1", 9), Inserted::Done);
    });
}

#[test]
fn a_start_is_refused_for_a_project_or_a_coordinator_that_is_gone() {
    each(|rig| {
        for state in [PodState::Removing, PodState::Removed] {
            rig.coordinator_is(state, None);
            assert_eq!(rig.insert("u1", 9), Inserted::CoordinatorRemoved);
        }
        rig.coordinator_is(PodState::Running, None);
        rig.projects.drop_placement(PROJECT, "d1", "/web").unwrap();
        rig.projects.delete(PROJECT).unwrap();
        assert_eq!(rig.insert("u1", 9), Inserted::UnknownProject);
        assert_eq!(rig.pods.list().unwrap(), Vec::new());
    });
}

#[test]
fn a_project_with_a_worker_pod_is_not_deleted() {
    each(|rig| {
        // Its last placement goes while the worker starts: the row stays.
        assert_eq!(rig.insert("u1", 9), Inserted::Done);
        assert!(!rig.projects.drop_placement(PROJECT, "d1", "/web").unwrap());
        assert_eq!(rig.projects.prune_empty_unplaced().unwrap(), 0);
        assert_eq!(
            rig.projects.delete(PROJECT).unwrap(),
            RowDelete::StillPlaced
        );
        let row = rig.pods.get("u1").unwrap().unwrap();
        let released = row.ended(Ended::Closed, 300).unwrap();
        let put = |pods| Beside {
            pods,
            ..Beside::default()
        };
        let releasing = put(vec![PodWrite::Put {
            row: Box::new(released),
            expected: WorkerState::Starting,
            instance: None,
            then: PodThen::default(),
        }]);
        assert!(rig
            .queue
            .change_beside(reads(300), &releasing, |_| ())
            .unwrap()
            .is_some());
        assert_eq!(
            rig.projects.delete(PROJECT).unwrap(),
            RowDelete::StillPlaced
        );
        let gone = put(vec![PodWrite::Delete("u1".into())]);
        assert!(rig
            .queue
            .change_beside(reads(301), &gone, |_| ())
            .unwrap()
            .is_some());
        assert_eq!(rig.projects.delete(PROJECT).unwrap(), RowDelete::Done);
    });
}

#[test]
fn what_is_written_beside_the_items_is_stored_though_no_item_changes() {
    each(|rig| {
        let task = rig.started_task();
        let row = rig.row("u1", Some(&task));
        assert_eq!(rig.pods.insert(&row, &places(9)).unwrap(), Inserted::Done);
        assert_eq!(rig.pods.starting(&task).unwrap(), Some(row.clone()));
        let audits = rig.audits();
        let done = rig
            .queue
            .change_beside(reads(300), &rig.started(&row, &task), |_| ())
            .unwrap();
        let (_, advanced, wrote) = done.expect("the row was starting");
        assert!(!advanced.changed);
        assert_eq!((wrote.messages.len(), wrote.audits.len()), (1, 1));
        assert_eq!(
            rig.pods.get("u1").unwrap().unwrap().state,
            WorkerState::Running
        );
        assert_eq!(rig.queue.of_unit("u1").unwrap().unwrap().task.id, task);
        assert_eq!((rig.units(), rig.audits() - audits), (1, 1));
        assert_eq!(rig.messages(), vec!["start-u1"]);
        // The same message again is not stored twice.
        let again = Beside {
            messages: vec![rig.message("start-u1")],
            ..Beside::default()
        };
        let (_, _, wrote) = rig
            .queue
            .change_beside(reads(301), &again, |_| ())
            .unwrap()
            .unwrap();
        assert_eq!((wrote.messages.len(), rig.messages().len()), (0, 1));
    });
}

#[test]
fn a_row_that_names_another_instance_is_not_overwritten() {
    each(|rig| {
        let row = rig.row("u1", None);
        rig.pods.insert(&row, &places(9)).unwrap();
        let named = WorkerRecord {
            instance: Some("prov-1".into()),
            ..row.clone()
        };
        let put = |write| Beside {
            pods: vec![write],
            ..Beside::default()
        };
        let made = put(PodWrite::put(&row, named));
        let done = rig.queue.change_beside(reads(250), &made, |_| ()).unwrap();
        assert!(done.is_some());
        let cancelled = row.ended(Ended::Closed, 250).unwrap();
        let stale = put(PodWrite::put(&row, cancelled));
        let done = rig.queue.change_beside(reads(251), &stale, |_| ()).unwrap();
        assert!(done.is_none(), "the instance would be left behind");
        let stored = rig.pods.get("u1").unwrap().unwrap();
        assert_eq!(stored.instance.as_deref(), Some("prov-1"));
    });
}

#[test]
fn a_row_in_another_state_takes_everything_back() {
    each(|rig| {
        let task = rig.started_task();
        let row = rig.row("u1", Some(&task));
        rig.pods.insert(&row, &places(9)).unwrap();
        let cancelled = row.ended(Ended::Closed, 250).unwrap();
        let cancel = Beside {
            pods: vec![PodWrite::Put {
                row: Box::new(cancelled.clone()),
                expected: WorkerState::Starting,
                instance: None,
                then: PodThen::default(),
            }],
            ..Beside::default()
        };
        assert!(rig
            .queue
            .change_beside(reads(250), &cancel, |_| ())
            .unwrap()
            .is_some());
        let audits = rig.audits();
        let beside = Beside {
            ended_start: Some((task.clone(), LastStart::Failed, None)),
            ..rig.started(&row, &task)
        };
        let lost = rig
            .queue
            .change_beside(reads(300), &beside, |board| {
                board.enter(
                    &task,
                    Phase::Todo,
                    micold_core::coordination::board::MoveCause::StartFailed,
                    300,
                );
            })
            .unwrap();
        assert!(lost.is_none());
        assert_eq!(rig.pods.get("u1").unwrap(), Some(cancelled));
        let stored = rig.queue.get(&task).unwrap().unwrap();
        assert!(stored.place_in(Phase::Implement), "{stored:?}");
        assert_eq!((stored.unit, stored.last_start), (None, None));
        assert_eq!((rig.units(), rig.audits() - audits), (0, 0));
        assert_eq!(rig.messages(), Vec::<String>::new());
    });
}

#[test]
fn the_end_of_a_start_is_kept_until_the_task_is_claimed_again() {
    each(|rig| {
        let task = rig.started_task();
        let second = rig.started_task();
        assert_eq!(rig.queue.get(&second).unwrap().unwrap().task.position, 1);
        let ended = Beside {
            ended_start: Some((
                task.clone(),
                LastStart::NoRoom,
                Some("worker.pod.no_node".into()),
            )),
            quiet: true,
            ..Beside::default()
        };
        let told = Beside {
            told: vec![task.clone()],
            ..Beside::default()
        };
        let enter = |phase, cause| {
            let task = task.clone();
            move |board: &mut micold_orchestrator::coordination::board_store::Loaded| {
                board.enter(&task, phase, cause, 300);
            }
        };
        use micold_core::coordination::board::MoveCause;
        rig.queue
            .change_beside(reads(300), &ended, enter(Phase::Todo, MoveCause::NoRoom))
            .unwrap()
            .unwrap();
        rig.queue
            .change_beside(reads(300), &told, |_| ())
            .unwrap()
            .expect("the task is in TODO");
        let of = |t: micold_orchestrator::coordination::queue_store::StoredTask| {
            (t.last_start, t.start_cause, t.told_at)
        };
        let cause = Some("worker.pod.no_node".to_owned());
        let stored = rig.queue.get(&task).unwrap().unwrap();
        assert_eq!(stored.task.position, 0, "before the one that came later");
        assert!(stored.place_in(Phase::Todo) && stored.bounces == 0);
        assert_eq!(of(stored), (Some(LastStart::NoRoom), cause, Some(300)));
        assert_eq!(rig.pods.quiet_until().unwrap(), Some(300 + 300));
        rig.queue
            .change(reads(301), enter(Phase::Implement, MoveCause::Started))
            .unwrap();
        assert_eq!(
            of(rig.queue.get(&task).unwrap().unwrap()),
            (None, None, None)
        );
    });
}

/// #2968: a wish that a user made meanwhile, or a place that was taken, is not written over.
#[test]
fn a_write_over_another_place_or_wish_takes_everything_back() {
    each(|rig| {
        let row = rig.row("u1", None);
        rig.pods.insert(&row, &places(9)).unwrap();
        let put = |old: &WorkerRecord, new: &WorkerRecord| {
            let beside = Beside {
                pods: vec![PodWrite::put(old, new.clone())],
                ..Beside::default()
            };
            let done = rig.queue.change_beside(reads(250), &beside, |_| ());
            done.unwrap().is_some()
        };
        let away = WorkerRecord {
            state: WorkerState::Kept,
            step: None,
            pod: PodAt::Away,
            ..row.clone()
        };
        assert!(put(&row, &away));
        let wanted = away.wanted_by_hand(240);
        assert!(put(&away, &wanted));
        assert!(!put(&away, &away), "the wish would be forgotten");
        assert!(put(&wanted, &wanted.admitted(241)));
        assert!(!put(&wanted, &wanted), "the place would be");

        // Its pod is there and it was asked for before: only when it was asked for again is new.
        let row = rig.row("u2", None);
        rig.pods.insert(&row, &places(9)).unwrap();
        let kept = WorkerRecord {
            state: WorkerState::Kept,
            step: None,
            by_hand: true,
            active_at: Some(100),
            ..row.clone()
        };
        assert!(put(&row, &kept));
        let again = kept.wanted_by_hand(800);
        assert_eq!((again.pod, again.by_hand), (kept.pod, kept.by_hand));
        assert!(put(&kept, &again));
        let suspends = WorkerRecord {
            pod: PodAt::Suspending,
            by_hand: false,
            ..kept.clone()
        };
        assert!(
            !put(&kept, &suspends),
            "its pod would go under the session that was just started"
        );
    });
}

/// #2968 FR-007: a look that began before a task was marked to run first knows no cluster. When it ends
/// while who takes a place reads the board, the board is read again: the first task keeps its place.
#[test]
fn a_look_without_the_cluster_does_not_hide_the_first_task() {
    each(|rig| {
        let look = || Look {
            own_pods: true,
            ..Look::default()
        };
        let mut asked = 0;
        assert_eq!(rig.queue.with_cluster(&places(1), || asked += 1), None);
        assert_eq!(asked, 0, "nothing was looked at yet");
        rig.queue.saw(look());
        let answer = rig.queue.with_cluster(&places(1), || {
            asked += 1;
            if asked == 1 {
                rig.queue.saw(look());
            }
            asked
        });
        assert_eq!(answer, Some(2));
        // #3193: one that knows none and then one that knows it again, both while the board is read.
        let mut asked = 0;
        let answer = rig.queue.with_cluster(&places(1), || {
            asked += 1;
            if asked == 1 {
                rig.queue.saw(look());
                rig.queue.saw(Look {
                    cluster: Some(places(1)),
                    ..look()
                });
            }
            asked
        });
        assert_eq!(answer, Some(2));
        // #3193: one made before the pod service was there does not say that workers get pods.
        rig.queue.saw(Look::default());
        let pods = rig.queue.with_cluster(&places(1), || {
            let rooms = rig.queue.board(&[]).unwrap().board.rooms.unwrap();
            rooms.pools.contains_key(&Pool::Pods)
        });
        assert_eq!(pods, Some(true));
    });
}

/// #2968 FR-005, FR-007: one without a pod takes no place, keeps one once it is wanted, and takes it
/// in the order of the book.
#[test]
fn a_worker_without_a_pod_frees_its_place_and_takes_it_again_in_its_turn() {
    each(|rig| {
        let store = |old: &WorkerRecord, new: &WorkerRecord| {
            let beside = Beside {
                pods: vec![PodWrite::put(old, new.clone())],
                ..Beside::default()
            };
            let done = rig.queue.change_beside(reads(250), &beside, |_| ());
            assert!(done.unwrap().is_some());
        };
        let full = Inserted::NoPlace(Refused::Full { limit: 2 });
        assert_eq!(rig.insert("u1", 2), Inserted::Done);
        let row = rig.row("u1", None);
        let going = WorkerRecord {
            state: WorkerState::Kept,
            step: None,
            on_node: true,
            pod: PodAt::Suspending,
            ..row.clone()
        };
        store(&row, &going);
        assert_eq!(rig.insert("u2", 2), full, "its pod may still run");
        rig.queue
            .change_beside(
                reads(250),
                &Beside {
                    quiet: true,
                    ..Beside::default()
                },
                |_| (),
            )
            .unwrap();
        let away = WorkerRecord {
            on_node: false,
            pod: PodAt::Away,
            ..going.clone()
        };
        store(&going, &away);
        assert_eq!(rig.pods.quiet_until().unwrap(), None, "its node is free");
        let wanted = away.wanted_by_hand(240);
        store(&away, &wanted);
        let kept = Inserted::NoPlace(Refused::ComesBack);
        assert_eq!(rig.insert("u2", 2), kept);
        let take_as_of = |limit, seen| {
            let cluster = places(limit);
            rig.pods.take_place(&wanted, &cluster, 260, seen).unwrap()
        };
        let take = |limit| take_as_of(limit, rig.pods.board_version().unwrap());
        assert_eq!(take(1), TookPlace::Waits);
        // A first task that was started a moment ago has its phase, and its pod's row comes next.
        let first = rig.started_task();
        let mark = |order: &str| {
            let sql = format!("UPDATE queue_tasks SET first_order = {order} WHERE id = '{first}'");
            let run = async { sqlx::query(&sql).execute(rig.db.pool()).await };
            rig.db.block_on(run).unwrap().unwrap();
        };
        mark("1");
        assert_eq!(take(2), TookPlace::Waits, "it goes first");
        mark("NULL");
        // #3193: what its caller read is from before a write of the board, which may have marked a
        // task first.
        let read = rig.pods.board_version().unwrap();
        rig.started_task();
        assert_eq!(take_as_of(2, read), TookPlace::Waits, "the board moved on");
        assert_eq!(take(2), TookPlace::Done);
        assert_eq!(take(3), TookPlace::Changed, "once");
        assert_eq!(rig.pods.get("u1").unwrap().unwrap().pod, PodAt::Resuming);
        assert_eq!(rig.insert("u2", 2), full);
    });
}

/// #2968 research R6.
#[test]
fn what_a_worker_of_before_received_is_filled_in_once() {
    each(|rig| {
        rig.insert("u1", 4);
        let received = || rig.pods.get("u1").unwrap().unwrap().received;
        assert_eq!(received(), None);
        rig.pods.fill_received("u1", &["web".to_owned()]).unwrap();
        rig.pods.fill_received("u1", &["other".to_owned()]).unwrap();
        assert_eq!(received(), Some(vec!["web".to_owned()]));
    });
}

#[test]
fn the_quiet_time_doubles_and_ends_with_a_pod_that_had_a_node() {
    each(|rig| {
        let with = |now: i64, beside: Beside| {
            rig.queue
                .change_beside(reads(now), &beside, |_| ())
                .unwrap()
                .unwrap();
            rig.pods.quiet_until().unwrap()
        };
        let quiet = |now| {
            let beside = Beside {
                quiet: true,
                ..Beside::default()
            };
            with(now, beside)
        };
        assert_eq!(rig.pods.quiet_until().unwrap(), None);
        let mut now = 1000;
        for minutes in [5, 10, 20, 40, 60, 60] {
            let until = now + minutes * 60;
            assert_eq!(quiet(now), Some(until));
            assert_eq!(quiet(until - 1), Some(until), "one that runs is not longer");
            now = until;
        }
        let placed = Beside {
            placed: true,
            ..Beside::default()
        };
        assert_eq!(with(now - 1, placed), Some(now), "it goes on");
        assert_eq!(quiet(now), Some(now + 300), "and the next one is short");
        for (unit, on_node, until) in [("u1", false, Some(now + 300)), ("u2", true, None)] {
            rig.insert(unit, 9);
            let row = WorkerRecord {
                on_node,
                state: WorkerState::Releasing,
                ..rig.row(unit, None)
            };
            let pods = vec![
                PodWrite::Put {
                    row: Box::new(row),
                    expected: WorkerState::Starting,
                    instance: None,
                    then: PodThen::default(),
                },
                PodWrite::Delete(unit.to_owned()),
            ];
            let gone = Beside {
                pods,
                ..Beside::default()
            };
            assert_eq!(with(now + 1, gone), until);
        }
        // The pod of an attempt that failed frees its node too, and its row stays for the next one.
        assert_eq!(quiet(now + 2), Some(now + 2 + 600));
        rig.insert("u3", 9);
        let fresh = rig.row("u3", None);
        let named = |instance: &str, on_node| WorkerRecord {
            instance: Some(instance.to_owned()),
            on_node,
            ..fresh.clone()
        };
        let put = |old: &WorkerRecord, new: WorkerRecord| {
            let pods = vec![PodWrite::put(old, new)];
            with(
                now + 3,
                Beside {
                    pods,
                    ..Beside::default()
                },
            )
        };
        let (waits, placed) = (named("i1", false), named("i1", true));
        for (old, new) in [
            (&fresh, waits.clone()),
            (&waits, placed.clone()),
            (&placed, placed.clone()),
        ] {
            assert_eq!(put(old, new), Some(now + 2 + 600));
        }
        assert_eq!(put(&placed, named("i2", false)), None);
    });
}

mod evidence {
    //! #2996 T026: the evidence of the workers and what their rows keep of it.

    use micold_core::coordination::message::StatePatch;
    use micold_core::coordination::worker_tuning::{
        EvidenceKind, Found, Health, Measurements, Sighting, WorkerFailure, KEPT_SECS,
    };
    use micold_orchestrator::coordination::worker_evidence_store::{
        SqlWorkerEvidenceStore, Tell, Unless,
    };

    use super::*;

    impl Rig {
        fn evidence(&self) -> SqlWorkerEvidenceStore {
            SqlWorkerEvidenceStore::new(Arc::clone(&self.db), TenantId::default())
        }

        pub(super) fn worker(&self, unit: &str) -> WorkerRecord {
            let row = self.row(unit, Some("t1"));
            assert_eq!(self.pods.insert(&row, &places(9)).unwrap(), Inserted::Done);
            row
        }

        fn write(&self, pod: PodWrite) {
            let beside = Beside {
                pods: vec![pod],
                ..Beside::default()
            };
            let wrote = self.queue.change_beside(reads(300), &beside, |_| {});
            assert!(wrote.unwrap().is_some());
        }

        pub(super) fn release(&self, row: &WorkerRecord) {
            let going = WorkerRecord {
                state: WorkerState::Releasing,
                ..row.clone()
            };
            self.write(PodWrite::put(row, going));
            self.write(PodWrite::Delete(row.unit.clone()));
        }

        fn failed(&self, row: &WorkerRecord, source: &str) -> Tell {
            Tell {
                message: NewMessage {
                    coordinator: self.coordinator.clone(),
                    kind: MessageKind::Event,
                    from_session: "runtime".into(),
                    to_session: None,
                    unit: Some(row.unit.clone()),
                    request_id: format!("worker_failed:{}:{source}", row.unit),
                    reply_to: None,
                    subject: "s".into(),
                    body: "{}".into(),
                    options: vec![],
                    outcome: None,
                    prs: vec![],
                    event_type: Some("worker_failed".into()),
                },
                unless: Unless::Unread(format!("worker_failed:{}:", row.unit)),
            }
        }
    }

    fn killed(value: &str, at: i64, source: &str) -> Sighting {
        Sighting {
            kind: EvidenceKind::OutOfMemory,
            measured: "1 killed".into(),
            value_in_force: value.into(),
            request_in_force: None,
            exit_code: Some(137),
            at,
            source: source.into(),
        }
    }

    fn found(sightings: Vec<Sighting>) -> Found {
        let last = sightings.last().cloned();
        Found {
            health: Health {
                failure: last.map(|seen| WorkerFailure {
                    kind: seen.kind,
                    at: seen.at,
                    limit: Some(seen.value_in_force),
                    exit_code: seen.exit_code,
                    source: seen.source,
                    attempt: 0,
                    told: true,
                    why: None,
                    waits_until: None,
                }),
                memory_peak_mib: Some(3900),
                memory_peak_at: Some(90),
                measurements: Measurements {
                    at: Some(95),
                    memory_mib: Some(3000),
                    ..Measurements::default()
                },
                report: Default::default(),
            },
            sightings,
            tell: vec![],
        }
    }

    #[test]
    fn repeats_are_one_record_and_another_value_kind_or_worker_is_another() {
        each(|rig| {
            let (one, two) = (rig.worker("u1"), rig.worker("u2"));
            let store = rig.evidence();
            let see = |row: &WorkerRecord, sighting: Sighting| {
                let stored = store
                    .record(row, &found(vec![sighting]), &[], None, 200)
                    .unwrap();
                assert_eq!(stored, Some(vec![]));
            };
            see(&one, killed("4Gi", 100, "a"));
            see(&one, killed("4Gi", 100, "a"));
            see(&one, killed("4Gi", 150, "b"));
            see(&one, killed("8Gi", 160, "c"));
            see(&two, killed("4Gi", 170, "d"));
            let used = Sighting {
                kind: EvidenceKind::MemoryUse,
                exit_code: None,
                ..killed("4Gi", 180, "e")
            };
            see(&one, used.clone());
            let all = store.of_project(PROJECT, 200).unwrap();
            let shown: Vec<_> = all
                .iter()
                .map(|r| {
                    (
                        r.unit.as_str(),
                        r.last.value_in_force.as_str(),
                        r.count,
                        r.first_at,
                        r.last.at,
                    )
                })
                .collect();
            assert_eq!(
                shown,
                [
                    ("u1", "4Gi", 1, 180, 180),
                    ("u2", "4Gi", 1, 170, 170),
                    ("u1", "8Gi", 1, 160, 160),
                    ("u1", "4Gi", 2, 100, 150)
                ]
            );
            assert_eq!(all[0].last, used);
            assert_eq!(all[3].last, killed("4Gi", 150, "b"));
            assert_eq!(all[3].coordinator, rig.coordinator);
            assert_eq!(all[3].task.as_deref(), Some("t1"));
            assert_eq!(store.of_project("other", 200).unwrap(), []);
        });
    }

    /// #3110 FR-018: another request in force is another record, and one that nobody could tell is
    /// neither.
    #[test]
    fn a_record_is_kept_for_each_memory_request() {
        each(|rig| {
            let one = rig.worker("u1");
            let store = rig.evidence();
            let requests = [None, Some("2Gi"), Some("unknown"), Some("2Gi")];
            for (n, request) in requests.into_iter().enumerate() {
                let at = 100 + i64::try_from(n).unwrap();
                let seen = Sighting {
                    request_in_force: request.map(str::to_owned),
                    ..killed("4Gi", at, &format!("s{n}"))
                };
                let stored = store.record(&one, &found(vec![seen]), &[], None, 200);
                assert_eq!(stored.unwrap(), Some(vec![]));
            }
            let all = store.of_project(PROJECT, 200).unwrap().into_iter();
            let shown: Vec<_> = all.map(|r| (r.last.request_in_force, r.count)).collect();
            let two = ("2Gi".to_owned(), 2);
            let unknown = ("unknown".to_owned(), 1);
            let some = |(request, count)| (Some(request), count);
            assert_eq!(shown, [some(two), some(unknown), (None, 1)]);
        });
    }

    /// A record of an older release has one value for both, and its eviction is for no known reason.
    #[test]
    fn a_record_from_before_reads_as_it_was() {
        each(|rig| {
            rig.run(&format!(
                "INSERT INTO worker_evidence (tenant_id, id, project, coordinator, unit, kind, \
                 measured, value_in_force, first_at, last_at, last_source) VALUES \
                 ('default', 'e1', '{PROJECT}', 'c', 'u', 'evicted', 'evicted', '4Gi', 100, 100, \
                 's')"
            ));
            let all = rig.evidence().of_project(PROJECT, 200).unwrap();
            assert_eq!(all[0].last.request_in_force, None);
            assert_eq!(all[0].last.kind, EvidenceKind::Evicted);
        });
    }

    #[test]
    fn the_row_keeps_the_failure_the_peak_and_the_measured_values() {
        each(|rig| {
            let row = rig.worker("u1");
            let store = rig.evidence();
            assert_eq!(store.health("u1").unwrap(), Some(Health::default()));
            assert_eq!(store.health("u9").unwrap(), None);
            let found = found(vec![killed("4Gi", 100, "a")]);
            store.record(&row, &found, &[], None, 200).unwrap();
            assert_eq!(store.health("u1").unwrap(), Some(found.health.clone()));
            // The driver's own write of the row leaves them.
            let mut next = row.clone();
            next.attempts = 1;
            rig.write(PodWrite::put(&row, next));
            assert_eq!(store.health("u1").unwrap(), Some(found.health));
        });
    }

    /// FR-040: kept over the unit's release, deleted after its time and with the project.
    #[test]
    fn a_record_outlives_its_worker_and_goes_after_thirty_days_or_with_the_project() {
        each(|rig| {
            let row = rig.worker("u1");
            let store = rig.evidence();
            store
                .record(&row, &found(vec![killed("4Gi", 100, "a")]), &[], None, 200)
                .unwrap();
            rig.release(&row);
            assert_eq!(rig.pods.get("u1").unwrap(), None);
            let late = found(vec![killed("4Gi", 190, "b")]);
            assert_eq!(
                store.record(&row, &late, &[], None, 200).unwrap(),
                None,
                "no row, no write"
            );
            let over = 100 + KEPT_SECS;
            assert_eq!(store.of_project(PROJECT, over - 1).unwrap().len(), 1);
            assert_eq!(
                store.of_project(PROJECT, over).unwrap(),
                [],
                "not read, deleted or not"
            );
            assert_eq!(store.expire(over - 1).unwrap(), 0);
            assert_eq!(store.expire(over).unwrap(), 1);

            let row = rig.worker("u2");
            store
                .record(&row, &found(vec![killed("4Gi", 100, "a")]), &[], None, 200)
                .unwrap();
            assert!(!rig.projects.drop_placement(PROJECT, "d1", "/web").unwrap());
            rig.release(&row);
            assert_eq!(rig.projects.delete(PROJECT).unwrap(), RowDelete::Done);
            assert_eq!(store.of_project(PROJECT, 200).unwrap(), []);

            // One that goes by itself.
            rig.projects.ensure(PROJECT, "d1", "/web").unwrap();
            let row = rig.worker("u3");
            store
                .record(&row, &found(vec![killed("4Gi", 100, "a")]), &[], None, 200)
                .unwrap();
            rig.release(&row);
            assert!(rig.projects.drop_placement(PROJECT, "d1", "/web").unwrap());
            assert_eq!(store.of_project(PROJECT, 200).unwrap(), []);
        });
    }

    /// FR-005: while a message is unread, a repeat only counts.
    #[test]
    fn a_repeat_is_told_only_once_the_last_message_is_read() {
        each(|rig| {
            let row = rig.worker("u1");
            let store = rig.evidence();
            let messages = SqlMessageStore::new(Arc::clone(&rig.db), TenantId::default());
            let see = |at: i64, source: &str| {
                let told = store.record(
                    &row,
                    &found(vec![killed("4Gi", at, source)]),
                    &[rig.failed(&row, source)],
                    None,
                    at,
                );
                told.unwrap().unwrap()
            };
            let first = see(100, "a");
            assert_eq!(first.len(), 1);
            assert_eq!(see(110, "b"), []);
            let all = messages.list(&rig.coordinator).unwrap();
            assert_eq!(all.len(), 1);
            assert!(!all[0].1.pointer_pending, "its line is not typed yet");
            assert_eq!(store.of_project(PROJECT, 200).unwrap()[0].count, 2);
            let read = StatePatch {
                acked_at: Some(120),
                ..StatePatch::default()
            };
            messages.patch(&first[0].id, &read).unwrap();
            assert_eq!(see(130, "c").len(), 1);
            // The same event, stored once whatever became of the message.
            messages.patch(&first[0].id, &read).unwrap();
            assert_eq!(see(130, "a"), []);
        });
    }
}

mod proposals {
    //! #2996 T037: the proposals of coordinators and their questions.

    use micold_core::coordination::message::{question_status, MessageState, QuestionStatus};
    use micold_core::coordination::worker_settings_view::Setting;
    use micold_core::coordination::worker_tuning::proposal::{Draft, Proposal, ProposalState};
    use micold_orchestrator::coordination::worker_proposals_store::{
        standing, Barred, End, SqlWorkerProposalStore, With,
    };

    use super::*;

    /// [`super::each`], with the project in the coordinator's selection.
    fn each(check: impl Fn(&Rig)) {
        super::each(|rig| {
            rig.selects(&[PROJECT]);
            check(rig);
        });
    }

    impl Rig {
        pub(super) fn selects(&self, projects: &[&str]) {
            let all = projects.iter().map(|project| (*project).to_owned());
            SqlCoordinatorStore::new(Arc::clone(&self.db), TenantId::default())
                .set_projects(&CoordinatorId::new(&self.coordinator), all.collect())
                .unwrap();
        }

        pub(super) fn run(&self, sql: &str) {
            let done = self
                .db
                .block_on(async { sqlx::query(sql).execute(self.db.pool()).await });
            done.unwrap().unwrap();
        }

        /// What `call` came to, when it began while a transaction with the lock of the board, which
        /// had done the statements of `sql` already, was not committed.
        pub(super) fn during<T: Send>(&self, sql: &str, call: impl FnOnce() -> T + Send) -> T {
            std::thread::scope(|scope| {
                let (locked, begin) = std::sync::mpsc::channel();
                let other = scope.spawn(move || {
                    let done = self.db.block_on(async {
                        let mut tx = self.db.pool().begin().await?;
                        let lock = "INSERT INTO board_versions (tenant_id, version) \
                                    VALUES ('default', 1) \
                                    ON CONFLICT (tenant_id) DO UPDATE SET version = 2";
                        for statement in std::iter::once(lock).chain(sql.split("; ")) {
                            sqlx::query(statement).execute(&mut *tx).await?;
                        }
                        locked.send(()).unwrap();
                        tokio::time::sleep(std::time::Duration::from_millis(400)).await;
                        tx.commit().await
                    });
                    done.unwrap().unwrap();
                });
                begin.recv().unwrap();
                let came = call();
                other.join().unwrap();
                came
            })
        }

        pub(super) fn proposals(&self) -> SqlWorkerProposalStore {
            SqlWorkerProposalStore::new(Arc::clone(&self.db), TenantId::default())
        }

        pub(super) fn proposal(
            &self,
            id: &str,
            setting: Setting,
            replaces: Option<&str>,
        ) -> Proposal {
            Proposal {
                id: id.into(),
                project: PROJECT.into(),
                setting,
                coordinator: self.coordinator.clone(),
                reason: "it ran out".into(),
                draft: Draft {
                    old_value: Some("6Gi".into()),
                    new_value: Some("12Gi".into()),
                    user_asked: true,
                    above_limit: Some("8Gi".into()),
                    ..Draft::default()
                },
                replaces: replaces.map(str::to_owned),
                state: ProposalState::Open,
                answered_by: None,
                answered_at: None,
                note: None,
                created_at: 100,
            }
        }

        fn said(&self, kind: MessageKind, request: &str) -> NewMessage {
            NewMessage {
                coordinator: self.coordinator.clone(),
                kind,
                from_session: "runtime".into(),
                to_session: None,
                unit: None,
                request_id: request.into(),
                reply_to: None,
                subject: "s".into(),
                body: "b".into(),
                options: vec![],
                outcome: None,
                prs: vec![],
                event_type: Some("worker_setting".into()),
            }
        }

        /// Whether `new` was stored, with a message and an audit entry of its own.
        pub(super) fn propose(&self, new: &Proposal) -> bool {
            let question = self.said(MessageKind::Question, &new.id);
            let stored = self
                .proposals()
                .propose(new, "web", &question, &self.with(&new.id));
            stored.unwrap().is_some()
        }

        pub(super) fn with(&self, about: &str) -> With {
            With {
                tell: vec![self.said(MessageKind::Event, &format!("told:{about}"))],
                audits: vec![NewAuditEntry::new(1, "a", "worker_setting", PROJECT, about).unwrap()],
                ..With::default()
            }
        }

        pub(super) fn question(&self, id: &str) -> MessageState {
            let all = SqlMessageStore::new(Arc::clone(&self.db), TenantId::default())
                .list(&self.coordinator)
                .unwrap();
            let mut its = all.into_iter().filter(|(m, _)| {
                m.message.kind == MessageKind::Question && m.message.request_id == id
            });
            its.next().unwrap().1
        }

        pub(super) fn states(&self) -> Vec<(String, ProposalState)> {
            let all = self.proposals().of_project(PROJECT).unwrap();
            all.into_iter().map(|p| (p.id, p.state)).collect()
        }

        pub(super) fn audited(&self) -> usize {
            let audit = SqlAuditStore::new(Arc::clone(&self.db), TenantId::default());
            let all = audit.recent(50, None).unwrap();
            all.iter().filter(|e| e.action == "worker_setting").count()
        }
    }

    /// #3110 FR-013.
    #[test]
    fn a_proposal_keeps_what_its_old_request_comes_from() {
        each(|rig| {
            let mut new = rig.proposal("p1", Setting::MemoryRequest, None);
            new.draft.old_basis = Some("the memory limit".into());
            assert!(rig.propose(&new));
            assert_eq!(rig.proposals().get("p1").unwrap(), Some(new));
        });
    }

    #[test]
    fn a_proposal_reads_back_and_asks_the_user_at_once() {
        each(|rig| {
            let new = rig.proposal("p1", Setting::Memory, None);
            assert!(rig.propose(&new));
            let store = rig.proposals();
            assert_eq!(store.get("p1").unwrap(), Some(new.clone()));
            assert_eq!(store.of_coordinator(&rig.coordinator).unwrap(), [new]);
            assert_eq!(store.get("p2").unwrap(), None);
            let asked = rig.question("p1");
            assert_eq!(question_status(&asked), QuestionStatus::Pending);
            assert_eq!((asked.escalated_at, asked.acked_at), (Some(100), Some(100)));
            assert!(!asked.pointer_pending, "its coordinator made it");
        });
    }

    /// FR-011: a newer one takes the place of the open one, all of it or nothing.
    #[test]
    fn a_newer_proposal_takes_the_place_of_the_one_it_names() {
        each(|rig| {
            assert!(rig.propose(&rig.proposal("p1", Setting::Memory, None)));
            assert!(rig.propose(&rig.proposal("cpu", Setting::Cpu, None)));
            let blind = rig.proposal("p2", Setting::Memory, None);
            assert!(!rig.propose(&blind), "another one is open");
            assert_eq!(
                (rig.states().len(), rig.audited()),
                (2, 2),
                "nothing of it is stored"
            );
            assert!(rig.propose(&rig.proposal("p2", Setting::Memory, Some("p1"))));
            let late = rig.proposal("p3", Setting::Memory, Some("p1"));
            assert!(!rig.propose(&late), "p1 is open no more");
            let (open, replaced) = (ProposalState::Open, ProposalState::Replaced);
            let mut states = rig.states();
            states.sort_by(|a, b| a.0.cmp(&b.0));
            let expected = [("cpu", open), ("p1", replaced), ("p2", open)];
            assert_eq!(states, expected.map(|(id, state)| (id.to_owned(), state)));
            assert_eq!(
                question_status(&rig.question("p1")),
                QuestionStatus::Dismissed
            );
            assert_eq!(
                question_status(&rig.question("p2")),
                QuestionStatus::Pending
            );
            assert_eq!(
                rig.proposals().successor("p1").unwrap().as_deref(),
                Some("p2")
            );
            assert_eq!(rig.audited(), 3);
        });
    }

    /// FR-011: of calls at the same moment one is stored; the others judge again.
    #[test]
    fn calls_at_the_same_moment_leave_one_open() {
        each(|rig| {
            for replaces in [None, Some("p0")] {
                let round = replaces.unwrap_or("p");
                let stored = std::thread::scope(|scope| {
                    let calls: Vec<_> = (0..4)
                        .map(|n| {
                            let id = if replaces.is_none() && n == 0 {
                                "p0".to_owned()
                            } else {
                                format!("{round}-{n}")
                            };
                            let new = rig.proposal(&id, Setting::Memory, replaces);
                            scope.spawn(move || rig.propose(&new))
                        })
                        .collect();
                    let done = calls.into_iter().map(|call| call.join().unwrap());
                    done.filter(|stored| *stored).count()
                });
                assert_eq!(stored, 1);
                let all = rig.proposals().of_project(PROJECT).unwrap();
                let (open, _) = standing(&all, &Setting::Memory);
                let open = open.unwrap().id.clone();
                if replaces.is_none() && open != "p0" {
                    // The second round replaces p0, whichever came first here.
                    let new = rig.proposal("p0", Setting::Memory, Some(&open));
                    assert!(rig.propose(&new));
                }
            }
            let open = |s: &(String, ProposalState)| s.1 == ProposalState::Open;
            assert_eq!(rig.states().iter().filter(|s| open(s)).count(), 1);
        });
    }

    #[test]
    fn a_proposal_ends_once() {
        each(|rig| {
            for id in ["p1", "p2"] {
                assert!(rig.propose(&rig.proposal(id, Setting::Memory, None)));
                let declined = End::Declined {
                    by: "ada".into(),
                    note: Some("no".into()),
                };
                let (end, other) = if id == "p1" {
                    (declined, End::Withdrawn)
                } else {
                    (End::Withdrawn, declined)
                };
                let store = rig.proposals();
                let with = rig.with(&format!("end {id}"));
                let told = store.end(id, &end, &with, 150).unwrap().unwrap();
                assert_eq!(told.len(), 1);
                assert_eq!(store.end(id, &other, &rig.with("late"), 160).unwrap(), None);
            }
            let declined = rig.proposals().get("p1").unwrap().unwrap();
            assert_eq!(declined.state, ProposalState::Declined);
            assert_eq!(declined.answered_by.as_deref(), Some("ada"));
            assert_eq!(
                (declined.answered_at, declined.note.as_deref()),
                (Some(150), Some("no"))
            );
            assert_eq!(
                question_status(&rig.question("p1")),
                QuestionStatus::Answered
            );
            assert_eq!(
                question_status(&rig.question("p2")),
                QuestionStatus::Dismissed
            );
            let all = rig.proposals().of_project(PROJECT).unwrap();
            let (open, declines) = standing(&all, &Setting::Memory);
            assert_eq!((open, declines.len(), declines[0].at), (None, 1, 150));
            assert_eq!(standing(&all, &Setting::Cpu), (None, vec![]));
            assert_eq!(rig.audited(), 4);
        });
    }

    #[test]
    fn a_users_prompt_is_known_to_its_coordinator() {
        each(|rig| {
            let store = rig.proposals();
            assert_eq!(store.last_user_prompt(&rig.coordinator).unwrap(), None);
            store.user_wrote(&rig.coordinator, 70).unwrap();
            assert_eq!(store.last_user_prompt(&rig.coordinator).unwrap(), Some(70));
            assert_eq!(store.last_user_prompt("nobody").unwrap(), None);
        });
    }

    #[test]
    fn the_proposals_of_a_project_go_with_it() {
        each(|rig| {
            assert!(rig.propose(&rig.proposal("p1", Setting::Memory, None)));
            let worker = rig.worker("u1");
            assert!(!rig.projects.drop_placement(PROJECT, "d1", "/web").unwrap());
            rig.release(&worker);
            assert_eq!(rig.projects.delete(PROJECT).unwrap(), RowDelete::Done);
            assert_eq!(rig.states(), []);
            assert_eq!(
                question_status(&rig.question("p1")),
                QuestionStatus::Dismissed
            );

            // One that goes by itself.
            rig.projects.ensure(PROJECT, "d1", "/web").unwrap();
            assert!(rig.propose(&rig.proposal("p2", Setting::Memory, None)));
            rig.selects(&[]);
            assert!(rig.projects.drop_placement(PROJECT, "d1", "/web").unwrap());
            assert_eq!(rig.states(), []);
            assert_eq!(
                question_status(&rig.question("p2")),
                QuestionStatus::Dismissed
            );
        });
    }

    /// FR-011: only for a project that is there, of a coordinator that has it and stays.
    #[test]
    fn nothing_is_proposed_for_a_project_or_a_coordinator_that_went() {
        each(|rig| {
            let store = rig.proposals();
            let barred = || store.barred(&rig.coordinator, (PROJECT, "web")).unwrap();
            let new = |id| rig.proposal(id, Setting::Memory, None);
            assert_eq!(barred(), None);
            assert!(!rig.projects.drop_placement(PROJECT, "d1", "/web").unwrap());
            assert_eq!(rig.projects.delete(PROJECT).unwrap(), RowDelete::Done);
            assert_eq!(barred(), Some(Barred::Unregistered), "still selected");
            assert!(!rig.propose(&new("p1")));

            rig.projects.ensure(PROJECT, "d1", "/web").unwrap();
            rig.selects(&["github.com/acme/other"]);
            assert_eq!(barred(), Some(Barred::NotSelected));
            assert!(!rig.propose(&new("p1")));

            rig.selects(&["web"]);
            assert_eq!(barred(), None, "by its name");
            for state in [PodState::Removing, PodState::Removed] {
                rig.coordinator_is(state, Some("prov-c"));
                assert_eq!(barred(), Some(Barred::Removed));
                assert!(!rig.propose(&new("p1")));
            }
            assert_eq!((rig.states(), rig.audited()), (vec![], 0));
            rig.coordinator_is(PodState::Running, Some("prov-c"));
            assert!(rig.propose(&new("p1")));
        });
    }

    /// The same when both happen at one moment, whichever is first.
    #[test]
    fn a_proposal_does_not_outlive_what_goes_at_the_same_moment() {
        each(|rig| {
            let new = |id| rig.proposal(id, Setting::Memory, None);
            for gone in [
                "DELETE FROM coordinator_projects",
                "UPDATE coordinator_runtime SET state = 'removing'",
                "DELETE FROM project_placements; DELETE FROM project_repositories; \
                 DELETE FROM project_registry",
            ] {
                assert!(!rig.during(gone, || rig.propose(&new("p1"))), "{gone}");
                rig.selects(&[PROJECT]);
                rig.coordinator_is(PodState::Running, Some("prov-c"));
                rig.projects.ensure(PROJECT, "d1", "/web").unwrap();
            }

            // A proposal that is being stored is seen by what ends it.
            let being_stored = "UPDATE worker_proposals SET project = 'github.com/acme/web', \
                                state = 'open'";
            let store = rig.proposals();
            let elsewhere = |id| {
                assert!(rig.propose(&new(id)));
                rig.run("UPDATE worker_proposals SET project = 'x', state = 'withdrawn'");
            };
            elsewhere("p1");
            let open = rig.during(being_stored, || store.open_of(&rig.coordinator).unwrap());
            assert_eq!(open.len(), 1);
            rig.selects(&[]);
            type Goes<'a> = (&'a str, Box<dyn Fn() + Send + Sync + 'a>);
            let goes: [Goes<'_>; 5] = [
                (
                    "drop_placement",
                    Box::new(|| {
                        assert!(rig.projects.drop_placement(PROJECT, "d1", "/web").unwrap());
                    }),
                ),
                (
                    "drop_daemon",
                    Box::new(|| {
                        assert_eq!(rig.projects.drop_daemon("d1").unwrap(), 1);
                    }),
                ),
                (
                    "reconcile",
                    Box::new(|| {
                        rig.projects.reconcile("d1", &[], Reconcile::Full).unwrap();
                    }),
                ),
                (
                    "delete",
                    Box::new(|| {
                        rig.projects.delete(PROJECT).unwrap();
                    }),
                ),
                (
                    "prune",
                    Box::new(|| {
                        assert_eq!(rig.projects.prune_empty_unplaced().unwrap(), 1);
                    }),
                ),
            ];
            for (name, go) in &goes {
                rig.run("UPDATE worker_proposals SET project = 'x', state = 'withdrawn'");
                if ["delete", "prune"].contains(name) {
                    rig.run("DELETE FROM project_placements");
                }
                rig.during(being_stored, go);
                assert_eq!(rig.states(), [], "{name}");
                rig.selects(&[PROJECT]);
                rig.projects.ensure(PROJECT, "d1", "/web").unwrap();
                elsewhere(name);
                rig.selects(&[]);
            }
        });
    }

    /// FR-011: who answers one that was replaced twice is shown the last one.
    #[test]
    fn the_successor_is_the_last_of_the_chain() {
        each(|rig| {
            for (id, replaces) in [("p1", None), ("p2", Some("p1")), ("p3", Some("p2"))] {
                assert!(rig.propose(&rig.proposal(id, Setting::Memory, replaces)));
            }
            for id in ["p1", "p2"] {
                let last = rig.proposals().successor(id).unwrap();
                assert_eq!(last.as_deref(), Some("p3"), "{id}");
            }
            assert_eq!(rig.proposals().successor("p3").unwrap(), None);
        });
    }
}

mod changes {
    //! #2996 T044, T046: the writes to the cluster that are under way, and the changes they end as.

    use micold_core::coordination::message::{question_status, QuestionStatus};
    use micold_core::coordination::worker_settings_view::Setting;
    use micold_core::coordination::worker_tuning::proposal::ProposalState;
    use micold_orchestrator::coordination::worker_evidence_store::SqlWorkerEvidenceStore;
    use micold_orchestrator::coordination::worker_proposals_store::{Barred, End};
    use micold_orchestrator::coordination::worker_settings_store::{
        Begun, SqlWorkerSettingsStore, Value, Write,
    };

    use super::*;

    fn each(check: impl Fn(&Rig)) {
        super::each(|rig| {
            rig.selects(&[PROJECT]);
            assert!(rig.propose(&rig.proposal("p1", Setting::Memory, None)));
            check(rig);
        });
    }

    fn write(change: &str, setting: Setting, proposal: &str) -> Write {
        Write {
            change: change.into(),
            project: PROJECT.into(),
            setting,
            proposal: Some(proposal.into()),
            reverts: None,
            by: ("u-1".into(), "jo".into()),
            old: Value::default(),
            new: Value {
                value: Some("12Gi".into()),
                above_limit: Some("8Gi".into()),
            },
            at: 200,
        }
    }

    impl Rig {
        fn changes(&self) -> SqlWorkerSettingsStore {
            SqlWorkerSettingsStore::new(Arc::clone(&self.db), TenantId::default())
        }

        fn begin(&self, write: &Write) -> Begun {
            let begun = self.changes().begin(write, &self.coordinator, "web");
            begun.unwrap()
        }

        fn finish(&self, change: &str) -> bool {
            let of = ("it ran out", Some(self.coordinator.as_str()));
            let done = self.changes().finish(change, of, &self.with(change), 210);
            done.unwrap().is_some()
        }

        fn count(&self, table: &str) -> i64 {
            let count = self.db.block_on(async {
                sqlx::query_scalar::<_, i64>(&format!("SELECT count(*) FROM {table}"))
                    .fetch_one(self.db.pool())
                    .await
            });
            count.unwrap().unwrap()
        }

        fn last(&self, setting: Setting) -> (String, Option<String>, Option<String>) {
            let store = SqlWorkerEvidenceStore::new(Arc::clone(&self.db), TenantId::default());
            let last = store.last_changes(PROJECT).unwrap();
            let last = last.get(setting.as_str()).unwrap().clone();
            (last.id, last.value, last.above_limit)
        }
    }

    /// A write is under way exactly while its proposal is `applying`, and ends as one change.
    #[test]
    fn a_write_ends_as_a_change_with_its_proposal() {
        each(|rig| {
            let new = write("w1", Setting::Memory, "p1");
            assert_eq!(rig.begin(&new), Begun::Yes);
            assert_eq!(rig.changes().under_way().unwrap(), [new]);
            assert_eq!(rig.states(), [("p1".into(), ProposalState::Applying)]);
            assert_eq!(
                question_status(&rig.question("p1")),
                QuestionStatus::Pending
            );
            let audited = rig.audited();
            assert!(rig.finish("w1"));
            assert_eq!(rig.changes().under_way().unwrap(), []);
            assert_eq!(rig.audited() - audited, 1);
            let stored = rig.proposals().get("p1").unwrap().unwrap();
            assert_eq!(stored.state, ProposalState::Confirmed);
            assert_eq!(
                (stored.answered_by.as_deref(), stored.answered_at),
                (Some("jo"), Some(210))
            );
            assert_eq!(
                question_status(&rig.question("p1")),
                QuestionStatus::Answered
            );
            let value = Some("12Gi".to_owned());
            assert_eq!(
                rig.last(Setting::Memory),
                ("w1".into(), value, Some("8Gi".into()))
            );
            assert!(!rig.finish("w1"), "once");
            assert!(!rig.changes().give_up("w1").unwrap());
            assert_eq!(rig.count("worker_changes"), 1);
            assert_eq!(rig.audited() - audited, 1);
        });
    }

    /// One write of a setting at a time, of the first who confirms; what is not open has none.
    #[test]
    fn a_setting_has_one_write_at_a_time() {
        each(|rig| {
            assert_eq!(rig.begin(&write("w1", Setting::Memory, "p1")), Begun::Yes);
            assert_eq!(
                rig.begin(&write("w2", Setting::Memory, "p1")),
                Begun::NotOpen
            );
            // A revert under way has no proposal, but the setting.
            assert!(rig.changes().give_up("w1").unwrap());
            rig.run(&format!(
                "INSERT INTO worker_settings_writes (tenant_id, project, setting, change_id, \
                 reverts, by_user, at) VALUES ('default', '{PROJECT}', 'memory', 'r1', 'w0', 'u', 1)"
            ));
            assert_eq!(
                rig.begin(&write("w3", Setting::Memory, "p1")),
                Begun::Settling
            );
            assert_eq!(rig.states(), [("p1".into(), ProposalState::Open)]);
            assert!(rig.propose(&rig.proposal("p2", Setting::Cpu, None)));
            assert_eq!(
                rig.begin(&write("w4", Setting::Cpu, "p2")),
                Begun::Yes,
                "another setting"
            );
        });
    }

    /// A write that did not land leaves an open proposal, which is answered as before; one that is
    /// `applying` takes no other end.
    #[test]
    fn a_write_that_is_given_up_leaves_the_proposal_open() {
        each(|rig| {
            assert_eq!(rig.begin(&write("w1", Setting::Memory, "p1")), Begun::Yes);
            let end = |end| {
                let ended = rig.proposals().end("p1", &end, &rig.with("end"), 220);
                ended.unwrap().is_some()
            };
            assert!(!end(End::Withdrawn));
            assert!(rig.changes().give_up("w1").unwrap());
            assert_eq!(rig.count("worker_changes"), 0);
            let stored = rig.proposals().get("p1").unwrap().unwrap();
            assert_eq!(stored, rig.proposal("p1", Setting::Memory, None));
            assert!(!rig.finish("w1"), "it is over");
            assert!(end(End::Outdated {
                why: "it is 5Gi now".into()
            }));
            let stored = rig.proposals().get("p1").unwrap().unwrap();
            assert_eq!(stored.state, ProposalState::Outdated);
            assert_eq!(stored.note.as_deref(), Some("it is 5Gi now"));
            assert_eq!(
                question_status(&rig.question("p1")),
                QuestionStatus::Dismissed
            );
        });
    }

    /// D56: a confirmation looks, under the lock of the board, whether the coordinator still has the
    /// project.
    #[test]
    fn nothing_is_confirmed_for_a_coordinator_that_lost_the_project() {
        each(|rig| {
            let new = write("w1", Setting::Memory, "p1");
            rig.selects(&["github.com/acme/other"]);
            assert_eq!(rig.begin(&new), Begun::Barred(Barred::NotSelected));
            rig.selects(&[PROJECT]);
            rig.coordinator_is(PodState::Removing, Some("prov-c"));
            assert_eq!(rig.begin(&new), Begun::Barred(Barred::Removed));
            rig.coordinator_is(PodState::Running, Some("prov-c"));
            assert_eq!(rig.changes().under_way().unwrap(), []);
            assert_eq!(rig.states(), [("p1".into(), ProposalState::Open)]);
            let begun = rig.during("DELETE FROM coordinator_projects", || rig.begin(&new));
            assert_eq!(begun, Begun::Barred(Barred::NotSelected));
        });
    }

    /// The newest change of a setting is the last one, also of two in one second.
    #[test]
    fn a_later_change_is_the_newest_also_within_a_second() {
        each(|rig| {
            for (change, proposal) in [("z", "p1"), ("a", "p2"), ("m", "p3")] {
                if proposal != "p1" {
                    assert!(rig.propose(&rig.proposal(proposal, Setting::Memory, None)));
                }
                assert_eq!(
                    rig.begin(&write(change, Setting::Memory, proposal)),
                    Begun::Yes
                );
                assert!(rig.finish(change));
                assert_eq!(rig.last(Setting::Memory).0, change);
            }
        });
    }

    /// Spec, *Edge Cases*: a project with confirmed changes stays when its coordinator and its last
    /// placement go; one that a user deletes takes them along, and a write that is under way.
    #[test]
    fn a_project_with_changes_stays_until_it_is_deleted() {
        each(|rig| {
            let memory = write("w1", Setting::Memory, "p1");
            assert_eq!(rig.begin(&memory), Begun::Yes);
            rig.selects(&[]);
            assert!(!rig.projects.drop_placement(PROJECT, "d1", "/web").unwrap());
            assert!(rig.finish("w1"));
            assert_eq!(rig.projects.prune_empty_unplaced().unwrap(), 0);
            rig.selects(&[PROJECT]);
            assert!(rig.propose(&rig.proposal("p2", Setting::Cpu, None)));
            assert_eq!(rig.begin(&write("w2", Setting::Cpu, "p2")), Begun::Yes);
            rig.selects(&[]);

            rig.run(&format!(
                "INSERT INTO worker_script_told VALUES ('default','{PROJECT}','c','h',1)"
            ));
            // One statement each: PostgreSQL prepares no more than one.
            rig.run(&format!(
                "INSERT INTO worker_setting_reports (tenant_id, project, setting, unit, value_hash, \
                 reported_at) VALUES ('default','{PROJECT}','env:A','u','v',1)"
            ));
            assert_eq!(rig.projects.delete(PROJECT).unwrap(), RowDelete::Done);
            for table in [
                "worker_script_told",
                "worker_setting_reports",
                "worker_changes",
                "worker_settings_writes",
                "worker_proposals",
            ] {
                assert_eq!(rig.count(table), 0, "{table}");
            }
            assert!(!rig.finish("w2"), "it went with the project");
        });
    }

    /// FR-031, FR-032: the changes of a project are listed in the order in which they were made, also
    /// those of several settings within a second, in pages; one is reverted while it is there.
    #[test]
    fn changes_are_paged_and_a_revert_needs_the_one_it_takes_back() {
        each(|rig| {
            let store = rig.changes();
            let made = [
                ("z", "p1", Setting::Memory),
                ("a", "p2", Setting::Cpu),
                ("m", "p3", Setting::Memory),
            ];
            for (change, proposal, setting) in made {
                if proposal != "p1" {
                    assert!(rig.propose(&rig.proposal(proposal, setting.clone(), None)));
                }
                assert_eq!(rig.begin(&write(change, setting, proposal)), Begun::Yes);
                assert!(rig.finish(change));
            }
            let page = |before: Option<&str>, count| {
                let (all, more) = store.changes(PROJECT, before, count).unwrap();
                (all.into_iter().map(|c| c.id).collect::<Vec<_>>(), more)
            };
            let ids = |all: &[&str]| all.iter().map(|id| (*id).to_owned()).collect::<Vec<_>>();
            assert_eq!(page(None, 3), (ids(&["m", "a", "z"]), false));
            assert_eq!(page(None, 2), (ids(&["m", "a"]), true));
            assert_eq!(page(Some("a"), 2), (ids(&["z"]), false));
            assert_eq!(page(Some("gone"), 2), (ids(&[]), false));
            assert_eq!(store.counts().unwrap()[PROJECT], 3);
            let last = store.change("m").unwrap().unwrap();
            assert_eq!((&last.setting, last.by.as_str()), (&Setting::Memory, "jo"));
            assert_eq!(last.coordinator.as_deref(), Some(rig.coordinator.as_str()));
            assert_eq!(last.new.above_limit.as_deref(), Some("8Gi"));

            let back = |id: &str, of: &str| Write {
                proposal: None,
                reverts: Some(of.into()),
                ..write(id, last.setting.clone(), "")
            };
            assert_eq!(store.begin_revert(&back("r1", "m")).unwrap(), Begun::Yes);
            let twice = store.begin_revert(&back("r2", "m")).unwrap();
            assert_eq!(twice, Begun::Settling);
            let done = store.finish("r1", ("back", None), &rig.with("r1"), 210);
            assert!(done.unwrap().is_some());
            let made = store.change("r1").unwrap().unwrap();
            assert_eq!(
                (made.reverts.as_deref(), made.coordinator),
                (Some("m"), None)
            );
            rig.selects(&[]);
            rig.projects.drop_placement(PROJECT, "d1", "/web").unwrap();
            assert_eq!(rig.projects.delete(PROJECT).unwrap(), RowDelete::Done);
            let gone = store.begin_revert(&back("r3", "m")).unwrap();
            assert_eq!(gone, Begun::Barred(Barred::Unregistered));
            assert_eq!(rig.count("worker_settings_writes"), 0);
        });
    }
}
