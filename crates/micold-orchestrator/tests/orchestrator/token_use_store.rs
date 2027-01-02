//! T040 (#3141, contracts/link.md *Storing*): a batch is stored once, in one transaction, on every
//! SQL backend.

use std::collections::BTreeMap;
use std::sync::Arc;

use micold_core::sessions::token_use::day::DayUse;
use micold_core::sessions::token_use::{
    Entry, EntryKind, Extra, Incomplete, Kinds, Opener, Owner, Part, PartKind, Source, Thing,
    ToolUse, UseBatch, UseRecord,
};
use micold_orchestrator::platform::store::StoreHandle;
use micold_orchestrator::sessions::token_use::{Stored, TokenUse};
use serde_json::json;
use sqlx::Row;

use super::store_support::{PostgresBackend, SqliteBackend};
use crate::coordinator_pods::read;
use crate::ws_support::{fast, Api};

const T: &str = "default";
const DAY: i64 = 86_400_000;
/// When the batches arrive.
const NOW: i64 = 100 * DAY + 5_000_000;

fn kinds(input: u64, output: u64) -> Kinds {
    Kinds {
        input,
        output,
        ..Kinds::default()
    }
}

fn owner(part: PartKind, name: &str) -> Owner {
    Owner::new(Source::Micold, part, Thing::Tool, name)
}

fn record(id: &str, at: i64, k: Kinds) -> UseRecord {
    UseRecord {
        id: id.into(),
        at,
        opener: Opener::User,
        turn_at: at,
        starts_turn: true,
        subagent: false,
        model: "m".into(),
        effort: None,
        kinds: k,
        excess: Kinds::default(),
        context: k.total(),
        sources: vec![(owner(PartKind::Tool, "report_pr"), k)],
        startup: vec![],
        used: vec![],
        tools: vec![],
        savings: vec![],
    }
}

fn batch(session: &str, requests: Vec<UseRecord>) -> UseBatch {
    UseBatch {
        n: 1,
        sent_at: NOW,
        session: session.into(),
        terminal: false,
        project: Some("batch-project".into()),
        requests,
        entries: vec![],
        at_least: false,
        incomplete: None,
    }
}

fn run(db: &StoreHandle, sql: &str) {
    db.block_on(async { sqlx::raw_sql(sql).execute(db.pool()).await })
        .unwrap()
        .unwrap_or_else(|e| panic!("{sql}: {e}"));
}

fn rows(db: &StoreHandle, sql: &'static str) -> Vec<sqlx::any::AnyRow> {
    db.block_on(async { sqlx::query(sql).fetch_all(db.pool()).await })
        .unwrap()
        .unwrap_or_else(|e| panic!("{sql}: {e}"))
}

fn count(db: &StoreHandle, table: &str) -> i64 {
    let sql: &'static str = format!("SELECT COUNT(*) FROM {table}").leak();
    db.block_on(async { sqlx::query_scalar(sql).fetch_one(db.pool()).await })
        .unwrap()
        .unwrap()
}

/// The stored days of `session`, by day.
fn days(db: &StoreHandle, session: &str) -> BTreeMap<i64, DayUse> {
    rows(db, "SELECT session_id, day, body FROM token_use_days")
        .iter()
        .filter(|r| r.get::<String, _>("session_id") == session)
        .map(|r| {
            let body = DayUse::from_json(&r.get::<String, _>("body")).unwrap();
            (r.get("day"), body)
        })
        .collect()
}

/// The totals by parts and by sources.
fn totals(days: &BTreeMap<i64, DayUse>) -> (u64, u64) {
    let parts = days.values().flat_map(|d| d.parts.values());
    let sources = days.values().flat_map(|d| d.sources.values());
    (
        parts.map(|c| c.kinds.total()).sum(),
        sources.map(|s| s.kinds.total()).sum(),
    )
}

fn parts(days: &BTreeMap<i64, DayUse>) -> Vec<(Part, u64)> {
    days.values()
        .flat_map(|d| d.parts.iter().map(|(c, u)| (c.part, u.kinds.total())))
        .collect()
}

fn done(stored: Stored) -> micold_orchestrator::sessions::token_use::Touched {
    match stored {
        Stored::Done(t) => t,
        Stored::NotYet => panic!("not stored"),
    }
}

/// A task `t1` of coordinator `c1`, its unit's session `s-task`; coordinator `c1`'s session
/// `s-coord`; a worker's instance `pod` with no unit linked.
fn world(db: &StoreHandle) {
    for sql in [
        "INSERT INTO coordinators (tenant_id, id) VALUES ('default','c1')",
        "INSERT INTO units (tenant_id, id, project, worktree, coordinator_id, attempt, state, \
         daemon_id, created_at, session_id) \
         VALUES ('default','u1','p1','w','c1',1,'running','d1',1,'s-task')",
        "INSERT INTO queue_tasks (tenant_id, id, coordinator_id, project, title, brief, position, \
         state, version, unit_id, created_at, updated_at) \
         VALUES ('default','t1','c1','p1','x','',1,'started',1,'u1',1,1)",
        "INSERT INTO coordinator_runtime (tenant_id, coordinator_id, placement, state, \
         series_started_at, session_id, updated_at) \
         VALUES ('default','c1','local','running',1,'s-coord',1)",
        "INSERT INTO worker_pods (tenant_id, unit_id, coordinator, project, branch, worktree, \
         start_id, state, instance, created_at, updated_at) \
         VALUES ('default','u9','c1','p1','b','w','s1','starting','pod',1,1)",
    ] {
        run(db, sql);
    }
}

fn a_batch_twice_out_of_order_and_from_two_daemons_counts_once(db: Arc<StoreHandle>) {
    world(&db);
    let store = TokenUse::new(Arc::clone(&db));
    let late = batch("s", vec![record("r2", NOW - 1, kinds(2, 0))]);
    let early = batch("s", vec![record("r1", NOW - DAY, kinds(1, 0))]);
    done(store.store(T, "d1", &late, NOW));
    done(store.store(T, "d1", &early, NOW));
    done(store.store(T, "d2", &late, NOW));
    done(store.store(T, "d2", &early, NOW));
    let got = days(&db, "s");
    assert_eq!(got.keys().copied().collect::<Vec<_>>(), [99, 100]);
    assert_eq!(totals(&got), (3, 3));
    assert_eq!(got[&100].turns[&Part::None], 1);
    let row = &rows(
        &db,
        "SELECT first_at, last_at, daemon_id, project FROM token_use_sessions",
    )[0];
    assert_eq!(row.get::<i64, _>("first_at"), NOW - DAY);
    assert_eq!(row.get::<i64, _>("last_at"), NOW - 1);
    // What the row says first stays.
    assert_eq!(row.get::<String, _>("daemon_id"), "d1");
    assert_eq!(row.get::<String, _>("project"), "batch-project");

    // Two at once.
    let store = Arc::new(TokenUse::new(Arc::clone(&db)));
    let both: Vec<_> = (0..2)
        .map(|i| {
            let store = Arc::clone(&store);
            let one = batch("s2", vec![record(&format!("x{i}"), NOW, kinds(5, 0))]);
            std::thread::spawn(move || store.store(T, "d1", &one, NOW))
        })
        .collect();
    for t in both {
        done(t.join().unwrap());
    }
    assert_eq!(totals(&days(&db, "s2")), (10, 10));
}

fn a_clock_offset_of_two_seconds_or_more_moves_the_times(db: Arc<StoreHandle>) {
    world(&db);
    let store = TokenUse::new(Arc::clone(&db));
    for (session, offset) in [("near", 1_999), ("far", 2_000), ("ahead", -2_000)] {
        let mut one = batch(session, vec![record(session, NOW, kinds(1, 0))]);
        one.sent_at = NOW - offset;
        done(store.store(T, "d1", &one, NOW));
    }
    let at = |s: &str| {
        rows(&db, "SELECT session_id, last_at FROM token_use_sessions")
            .iter()
            .find(|r| r.get::<String, _>("session_id") == s)
            .map(|r| r.get::<i64, _>("last_at"))
    };
    assert_eq!(at("near"), Some(NOW));
    assert_eq!(at("far"), Some(NOW + 2_000));
    assert_eq!(at("ahead"), Some(NOW - 2_000));
}

fn a_sessions_owner_gives_its_parts(db: Arc<StoreHandle>) {
    world(&db);
    run(
        &db,
        "INSERT INTO board_moves (tenant_id, seq, task_id, from_phase, to_phase, cause, at, at_ms) \
         VALUES ('default',1,'t1','todo','plan','started',1,1000)",
    );
    run(
        &db,
        "INSERT INTO messages (tenant_id, id, kind, seq, created_at, coordinator_id, \
         from_session, request_id, subject, body) \
         VALUES ('default','m','question',1,1,'c1','f','r','','')",
    );
    let store = TokenUse::new(Arc::clone(&db));
    let one = batch("s-task", vec![record("a", NOW, kinds(1, 0))]);
    let touched = done(store.store(T, "d1", &one, NOW));
    assert_eq!(
        (touched.task.as_deref(), touched.handed_by.as_deref()),
        (Some("t1"), Some("c1"))
    );
    assert_eq!(touched.project.as_deref(), Some("p1"));
    assert_eq!(parts(&days(&db, "s-task")), [(Part::Plan, 1)]);

    let mut pointer = record("b", NOW, kinds(2, 0));
    pointer.opener = Opener::Pointer;
    let touched = done(store.store(T, "d1", &batch("s-coord", vec![pointer]), NOW));
    assert_eq!(touched.coordinator.as_deref(), Some("c1"));
    assert_eq!(touched.project, None);
    assert_eq!(parts(&days(&db, "s-coord")), [(Part::WorkerQuestions, 2)]);
}

fn an_unlinked_workers_session_waits_a_minute(db: Arc<StoreHandle>) {
    world(&db);
    let store = TokenUse::new(Arc::clone(&db));
    let linked = batch("s-late", vec![record("a", NOW, kinds(1, 0))]);
    let never = batch("s-never", vec![record("b", NOW, kinds(1, 0))]);
    for one in [&linked, &never] {
        assert_eq!(store.store(T, "pod", one, NOW), Stored::NotYet);
        assert_eq!(store.store(T, "pod", one, NOW + 59_999), Stored::NotYet);
    }
    assert_eq!(count(&db, "token_use_requests"), 0);
    run(
        &db,
        "INSERT INTO units (tenant_id, id, project, worktree, coordinator_id, attempt, state, \
         daemon_id, created_at, session_id) \
         VALUES ('default','u9','p1','w9','c1',1,'running','pod',1,'s-late')",
    );
    let touched = done(store.store(T, "pod", &linked, NOW + 10_000));
    assert_eq!(touched.project.as_deref(), Some("p1"));
    let touched = done(store.store(T, "pod", &never, NOW + 60_000));
    assert_eq!(touched.task, None);
    assert_eq!(touched.project.as_deref(), Some("batch-project"));
}

fn sources_that_do_not_sum_to_the_kinds_are_made_to(db: Arc<StoreHandle>) {
    let store = TokenUse::new(Arc::clone(&db));
    let mut short = record("a", NOW, kinds(10, 4));
    short.sources = vec![(owner(PartKind::Tool, "x"), kinds(3, 4))];
    let mut long = record("b", NOW, kinds(3, 0));
    long.sources = vec![
        (owner(PartKind::Tool, "x"), kinds(4, 1)),
        (owner(PartKind::Tool, "y"), kinds(2, 0)),
    ];
    done(store.store(T, "d1", &batch("s", vec![short, long]), NOW));
    let got = days(&db, "s");
    assert_eq!(totals(&got), (17, 17));
    let not_explained = Owner::new(Source::ClaudeCode, PartKind::NotExplained, Thing::Other, "");
    assert_eq!(got[&100].sources[&not_explained].kinds, kinds(7, 0));
    assert_eq!(
        got[&100].sources[&owner(PartKind::Tool, "y")].kinds,
        kinds(1, 0)
    );
}

fn entry(id: &str, request: &str) -> (EntryKind, Entry) {
    let entry = Entry {
        id: id.into(),
        request_id: request.into(),
        began_at: NOW,
        label: "l".into(),
        context: 0,
        tokens: 1,
        requests: 1,
        carried: 0,
        weighted: 0,
        extra: Extra::None,
    };
    (EntryKind::Output, entry)
}

fn an_entry_of_another_sessions_request_is_left_out(db: Arc<StoreHandle>) {
    let store = TokenUse::new(Arc::clone(&db));
    let first = batch("s1", vec![record("a", NOW, kinds(1, 0))]);
    done(store.store(T, "d1", &first, NOW));
    let mut second = batch("s2", vec![record("b", NOW, kinds(1, 0))]);
    second.entries = vec![entry("copied", "a"), entry("own", "b")];
    done(store.store(T, "d1", &second, NOW));
    let ids: Vec<String> = days(&db, "s2")[&100]
        .outputs
        .iter()
        .map(|e| e.id.clone())
        .collect();
    assert_eq!(ids, ["own"]);
}

fn a_failed_transaction_stores_nothing(db: Arc<StoreHandle>) {
    let store = TokenUse::new(Arc::clone(&db));
    run(&db, "DROP TABLE token_use_days");
    let one = batch("s", vec![record("a", NOW, kinds(1, 0))]);
    assert_eq!(store.store(T, "d1", &one, NOW), Stored::NotYet);
    assert_eq!(count(&db, "token_use_requests"), 0);
    assert_eq!(count(&db, "token_use_sessions"), 0);
}

fn a_batch_may_hold_only_at_least_or_another_cli(db: Arc<StoreHandle>) {
    let store = TokenUse::new(Arc::clone(&db));
    let mut only = batch("s", vec![]);
    only.at_least = true;
    done(store.store(T, "d1", &only, NOW));
    let mut other = batch("o", vec![]);
    other.incomplete = Some(Incomplete::OtherCli);
    done(store.store(T, "d1", &other, NOW));
    let got: Vec<(String, i64, Option<String>)> = rows(
        &db,
        "SELECT session_id, at_least, incomplete FROM token_use_sessions ORDER BY session_id",
    )
    .iter()
    .map(|r| (r.get("session_id"), r.get("at_least"), r.get("incomplete")))
    .collect();
    assert_eq!(
        got,
        [
            ("o".into(), 0, Some("other_cli".into())),
            ("s".into(), 1, None)
        ]
    );
    // The last batch's.
    done(store.store(T, "d1", &batch("s", vec![]), NOW));
    let at_least = rows(
        &db,
        "SELECT at_least FROM token_use_sessions WHERE session_id = 's'",
    );
    assert_eq!(at_least[0].get::<i64, _>("at_least"), 0);
    // A batch without requests says nothing of when its session was at work.
    let worked = batch("w", vec![record("w1", NOW - 5_000, kinds(1, 0))]);
    done(store.store(T, "d1", &worked, NOW));
    let mut later = batch("w", vec![]);
    later.sent_at = NOW + 60_000;
    done(store.store(T, "d1", &later, NOW + 60_000));
    let times = rows(
        &db,
        "SELECT first_at, last_at FROM token_use_sessions WHERE session_id = 'w'",
    );
    let times: (i64, i64) = (times[0].get("first_at"), times[0].get("last_at"));
    assert_eq!(times, (NOW - 5_000, NOW - 5_000));
}

/// FR-011: what was stored is not attributed again, whatever a later launch says.
fn stored_days_stay_as_they_are(db: Arc<StoreHandle>) {
    let store = TokenUse::new(Arc::clone(&db));
    let one = batch("s", vec![record("a", NOW, kinds(3, 0))]);
    done(store.store(T, "d1", &one, NOW));
    let before = days(&db, "s");
    let mut again = one.clone();
    again.requests[0].sources = vec![(owner(PartKind::RolePrompt, ""), kinds(3, 0))];
    done(store.store(T, "d1", &again, NOW));
    assert_eq!(days(&db, "s"), before);
}

/// FR-008: the parts and the sources sum to the total.
fn over_many_batches_parts_and_sources_sum_to_the_total(db: Arc<StoreHandle>) {
    let store = TokenUse::new(Arc::clone(&db));
    // A small generator of its own: the same batches on every run.
    let mut seed = 7_u64;
    let mut next = |n: u64| {
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
        (seed >> 33) % n
    };
    let mut expected = BTreeMap::new();
    for _ in 0..30 {
        let requests: Vec<UseRecord> = (0..next(5))
            .map(|_| {
                let id = next(60);
                let k = kinds(id * 7 + 1, id);
                let mut r = record(&format!("r{id}"), NOW - (id as i64 % 3) * DAY, k);
                r.model = format!("m{}", id % 4);
                r.sources = vec![
                    (owner(PartKind::Tool, "a"), kinds(next(200), next(9))),
                    (owner(PartKind::Tool, "b"), kinds(next(200), 0)),
                ];
                expected.insert(id, k.total());
                r
            })
            .collect();
        done(store.store(T, "d1", &batch("s", requests), NOW));
    }
    let total: u64 = expected.values().sum();
    assert_eq!(totals(&days(&db, "s")), (total, total));
}

macro_rules! on_each_backend {
    ($($case:ident),* $(,)?) => {
        mod sqlite {
            $(#[test]
            fn $case() {
                let backend = super::SqliteBackend::new();
                super::$case(backend.handle());
            })*
        }
        mod postgres {
            $(#[test]
            fn $case() {
                if let Some(backend) = super::PostgresBackend::new() {
                    super::$case(backend.handle());
                }
            })*
        }
    };
}

on_each_backend!(
    a_batch_twice_out_of_order_and_from_two_daemons_counts_once,
    a_clock_offset_of_two_seconds_or_more_moves_the_times,
    a_sessions_owner_gives_its_parts,
    an_unlinked_workers_session_waits_a_minute,
    sources_that_do_not_sum_to_the_kinds_are_made_to,
    an_entry_of_another_sessions_request_is_left_out,
    a_failed_transaction_stores_nothing,
    a_batch_may_hold_only_at_least_or_another_cli,
    stored_days_stay_as_they_are,
    over_many_batches_parts_and_sources_sum_to_the_total,
);

/// The bound of SC-005 in a debug build, as a multiple of [`reading`] the same history in the same
/// run: a time limit in seconds failed on a busy machine (#3534). In a release build the page has 2 s.
const SC005_DEBUG_FACTOR: u32 = 8;
/// How often one view is asked in a debug build before it counts as too slow: a busy machine can
/// stall one attempt.
const SC005_DEBUG_ATTEMPTS: usize = 5;

/// How long this machine takes, now, to read `times` day bodies as plain JSON. Not [`DayUse`]'s own
/// parser: a slower one would slow the reference along with the view.
fn reading(body: &str, times: usize) -> std::time::Duration {
    let started = std::time::Instant::now();
    for _ in 0..times {
        std::hint::black_box(serde_json::from_str::<serde_json::Value>(body).unwrap());
    }
    started.elapsed()
}

/// A day of a session: `full` reaches the limits of a stored body (data-model.md *DayUse*),
/// otherwise it is one of a few requests.
fn view_day(full: bool) -> String {
    let (names, lists) = if full { (101, 20) } else { (10, 3) };
    let mut day = DayUse::default();
    let k = kinds(4_000, 4_000);
    let name = |p: &str, i: usize| format!("{p}{i:03}{}", "n".repeat(60));
    for i in 0..names {
        let mut request = record(&format!("r{i}"), NOW, k);
        request.model = name("m", i % 25);
        request.sources = [
            Thing::Tool,
            Thing::Server,
            Thing::Skill,
            Thing::Agent,
            Thing::Hook,
            Thing::Command,
            Thing::File,
        ]
        .into_iter()
        .map(|thing| {
            let owner = Owner::new(Source::Harness, PartKind::Instructions, thing, name("x", i));
            (owner, k)
        })
        .collect();
        request.tools = vec![(
            name("t", i),
            ToolUse {
                calls: 1,
                added: 4_000,
                carried: 4_000,
                ..ToolUse::default()
            },
        )];
        day.add_record(Part::CiFixes(i as u32 % 20), &request);
    }
    for i in 0..lists {
        for kind in [
            EntryKind::Output,
            EntryKind::Read,
            EntryKind::Rebuild,
            EntryKind::Compaction,
            EntryKind::Agent,
        ] {
            let mut of = entry(&format!("e{i}"), "r0").1;
            of.label = "l".repeat(96);
            day.add_entry(kind, &of);
        }
    }
    day.limit();
    day.to_json().unwrap()
}

/// `tasks` tasks of `project`, each a session of `days` days with `body`, the sessions of
/// coordinator `coordinator` when it is one's own.
async fn a_history(
    db: &StoreHandle,
    project: Option<&str>,
    coordinator: Option<&str>,
    tasks: usize,
    days: i64,
    body: &str,
) {
    let mut conn = db.pool().acquire().await.unwrap();
    sqlx::query("BEGIN").execute(&mut *conn).await.unwrap();
    let today = micold_orchestrator::coordination::board::wall_ms() / DAY;
    for n in 0..tasks {
        let session = format!("{}-{n}", coordinator.or(project).unwrap());
        let task = project.map(|_| format!("task-{n}"));
        if let Some(task) = &task {
            sqlx::query(
                "INSERT INTO queue_tasks (tenant_id, id, coordinator_id, project, title, brief, \
                 position, state, version, created_at, updated_at) \
                 VALUES ('default',$1,'c1','p500','a task of the board','',1,'started',1,1,1)",
            )
            .bind(task.clone())
            .execute(&mut *conn)
            .await
            .unwrap();
        }
        sqlx::query(
            "INSERT INTO token_use_sessions (tenant_id, session_id, daemon_id, project, \
             coordinator_id, task_id, first_at, last_at) VALUES ('default',$1,'d',$2,$3,$4,$5,$5)",
        )
        .bind(session.clone())
        .bind(project.map(str::to_owned))
        .bind(coordinator.map(str::to_owned))
        .bind(task)
        .bind(today * DAY)
        .execute(&mut *conn)
        .await
        .unwrap();
        for day in 0..days {
            sqlx::query(
                "INSERT INTO token_use_days (tenant_id, session_id, day, body) \
                 VALUES ('default',$1,$2,$3)",
            )
            .bind(session.clone())
            .bind(today - day)
            .bind(body.to_owned())
            .execute(&mut *conn)
            .await
            .unwrap();
        }
    }
    sqlx::query("COMMIT").execute(&mut *conn).await.unwrap();
}

/// SC-005: a project with 500 tasks and a coordinator with 90 full days show within 2 s in a
/// release build, and within [`SC005_DEBUG_FACTOR`] times the reading of their days in a debug one.
#[tokio::test(flavor = "multi_thread")]
async fn sc005_a_view_of_a_large_history_is_shown_in_time() {
    let api = Api::start_with_tokens(fast(), |_, _| {}).await;
    read(api.orchestrator.dir.path(), |db| {
        db.block_on(async {
            sqlx::query("INSERT INTO coordinators (tenant_id, id) VALUES ('default','c1')")
                .execute(db.pool())
                .await
                .unwrap();
            a_history(&db, Some("p500"), None, 500, 3, &view_day(false)).await;
            let full = view_day(true);
            println!("a full day: {} bytes", full.len());
            a_history(&db, None, Some("c90"), 1, 90, &full).await;
        })
        .unwrap();
    })
    .await;

    let mut ws = api.client().await;
    for (kind, id, body, days) in [
        ("project", "p500", view_day(false), 500 * 3),
        ("coordinator", "c90", view_day(true), 90),
    ] {
        for period in ["d90", "all"] {
            let asked = json!({"id": 1, "type": "get_token_use",
                "subject": {"kind": kind, "id": id}, "period": period});
            let mut shown_in_time = false;
            let mut attempts = Vec::new();
            let allowed = match cfg!(debug_assertions) {
                true => SC005_DEBUG_ATTEMPTS,
                false => 1,
            };
            while !shown_in_time && attempts.len() < allowed {
                let bound = match cfg!(debug_assertions) {
                    true => reading(&body, days) * SC005_DEBUG_FACTOR,
                    false => std::time::Duration::from_secs(2),
                };
                let started = std::time::Instant::now();
                let said = ws.ask(asked.clone()).await;
                let took = started.elapsed();
                println!("SC-005 {kind} {period}: {took:?} of {bound:?}");
                assert_eq!(said["type"], "token_use", "{said}");
                assert!(said["view"]["total"]["total"].as_u64() > Some(0), "{said}");
                shown_in_time = took < bound;
                attempts.push((took, bound));
            }
            assert!(shown_in_time, "{kind} {period} (took, bound): {attempts:?}");
        }
    }
}
