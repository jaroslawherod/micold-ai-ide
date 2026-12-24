//! W1 to W4 of specs/2915-worker-pods/quickstart.md B.

use std::collections::BTreeSet;
use std::panic::{catch_unwind, resume_unwind, AssertUnwindSafe};
use std::time::Duration;

use micold_e2e::platform::env::cluster_or_skip;
use micold_e2e::platform::mcp_tools::binding_files_in;
use serde_json::{json, Value};

use crate::crew::{kubectl, Crew, TOKEN};
use crate::support::{claude_sessions_lock, ok, Api};

/// How long a worker may take from its start until its session runs (US1.2).
const STARTS: Duration = Duration::from_secs(180);
/// How long a released pod may take until nothing of it is left (US2.1).
const RELEASED: Duration = Duration::from_secs(60);

/// Commits a file in the worker's worktree on `daemon`.
const COMMIT: &str = "echo w >w.txt && git add w.txt && \
    git -c user.name=e2e -c user.email=e2e@example.invalid commit -qm w";

#[test]
fn w1_each_worker_gets_a_pod_of_its_own_and_the_places_are_the_limit() {
    let Some(cluster) = cluster_or_skip("workers::w1") else {
        return;
    };
    let _alone = claude_sessions_lock();
    let api = Api::open(&cluster);
    let crew = Crew::start(&api, "e2e-w1");
    let tasks = ["one", "two", "three"].map(|t| crew.enqueue(t));

    let first = crew.start_task(&tasks[0]);
    let second = crew.start_task(&tasks[1]);
    assert_ne!(first, second);
    let (code, message) = crew.refused(&tasks[2]);
    assert_eq!(code, "no_capacity", "{message}");
    assert!(message.contains('3'), "it names the places: {message}");

    let mut running = BTreeSet::new();
    for _ in 0..2 {
        let daemon = crew.runs(&running, STARTS);
        running.insert(daemon);
    }
    assert_eq!(crew.instances().len(), 2, "{:?}", crew.instances());
    for daemon in &running {
        let size = kubectl(
            &cluster,
            &[
                "get",
                "pods",
                "-l",
                &format!("micold.dev/daemon={daemon}"),
                "-o",
                "jsonpath={.items[*].spec.containers[0].resources.limits.cpu} \
                 {.items[*].spec.containers[0].resources.limits.memory}",
            ],
        );
        assert_eq!(size, "500m 1610612736", "the worker entry's limits");
        let origin = crew.in_worktree(daemon, "git remote get-url origin");
        assert!(
            origin.contains("octo/repo"),
            "its worktree is of {origin:?}"
        );
    }
    // SC-002: one worker in each worker's pod, and none in the coordinator's.
    for daemon in running.iter().chain([&crew.daemon]) {
        assert_eq!(binding_files_in(&cluster, daemon).len(), 1, "on {daemon}");
    }
    api.until("both starts told", Duration::from_secs(30), || {
        (crew.events("worker_started") == 2).then_some(())
    });
}

#[test]
fn w2_a_closed_worker_whose_work_is_pushed_gives_its_place_to_the_next_task() {
    let Some(cluster) = cluster_or_skip("workers::w2") else {
        return;
    };
    let _alone = claude_sessions_lock();
    let api = Api::open(&cluster);
    let crew = Crew::start(&api, "e2e-w2");
    let tasks = ["one", "two", "three"].map(|t| crew.enqueue(t));
    let (unit, daemon) = crew.run_task(&tasks[0], STARTS);
    let (_, other) = crew.run_task(&tasks[1], STARTS);
    assert_eq!(crew.refused(&tasks[2]).0, "no_capacity");

    // Not the session's shell, whose environment sends github.com to the fake with the token.
    let push = format!(
        "{COMMIT} && git -c url.\"http://x-access-token:{TOKEN}@fake-github:8080/\".insteadOf=https://github.com/ \
         push -q origin HEAD && echo pushed"
    );
    let pushed = crew.in_worktree(&daemon, &push);
    assert!(pushed.contains("pushed"), "{pushed}");
    // The room there was when the tasks were queued is told; no more is while that is unread.
    crew.read_all();
    crew.tools.call("close_unit", json!({"session":unit}));
    crew.gone(&daemon, RELEASED);

    api.until("the third task announced", Duration::from_secs(60), || {
        (crew.events("capacity_free") > 0).then_some(())
    });
    assert_eq!(crew.events("capacity_free"), 1);
    assert_eq!(crew.events(&tasks[2]), 1, "it is announced once");
    let before = BTreeSet::from([other]);
    crew.start_task(&tasks[2]);
    crew.runs(&before, Duration::from_secs(240));
}

#[test]
fn w3_unsaved_work_keeps_the_pod_until_the_owner_discards_it() {
    let Some(cluster) = cluster_or_skip("workers::w3") else {
        return;
    };
    let _alone = claude_sessions_lock();
    let api = Api::open(&cluster);
    let crew = Crew::start(&api, "e2e-w3");
    let task = crew.enqueue("one");
    let (unit, daemon) = crew.run_task(&task, STARTS);
    let made = crew.in_worktree(&daemon, "echo draft >draft.txt && echo made");
    assert!(made.contains("made"), "{made}");
    crew.tools.call("close_unit", json!({"session":unit}));

    let kept = api.until("the kept pod", Duration::from_secs(90), || {
        crew.children()
            .into_iter()
            .find(|c| c["pod"]["state"] == "kept")
    });
    assert!(kept["pod"].to_string().contains("draft.txt"), "{kept}");
    assert_eq!(kept["pod"]["can_discard"], true, "{kept}");
    api.until("the coordinator told", Duration::from_secs(30), || {
        (crew.events("worker_kept") == 1).then_some(())
    });
    // It stays: more than one look of the driver at a kept pod.
    std::thread::sleep(Duration::from_secs(45));
    assert_eq!(crew.workers(), std::slice::from_ref(&daemon));

    let discard = |seen: &str| {
        ok(
            api.connect()
                .ask(json!({"type":"discard_worker_pod","unit":kept["unit"],"seen":seen}))
                .expect("discard_worker_pod"),
            "discard_worker_pod",
        )
    };
    let asked = discard("");
    assert_eq!(asked["type"], "loss_confirmation", "{asked}");
    assert!(asked.to_string().contains("draft.txt"), "{asked}");
    let digest = asked["workers"][0]["digest"].as_str().expect("a digest");
    let done = discard(digest);
    assert_ne!(done["type"], "loss_confirmation", "{done}");
    crew.gone(&daemon, RELEASED);
}

/// Changes the template of the release.
fn patch_template(api: &Api, spec: Value) {
    let patch = json!({ "spec": spec }).to_string();
    kubectl(
        &api.cluster,
        &[
            "patch",
            "daemontemplate",
            "default",
            "--type",
            "merge",
            "-p",
            &patch,
        ],
    );
}

/// The CPU of the template's worker entry.
fn worker_cpu(api: &Api, cpu: &str) {
    patch_template(
        api,
        json!({"roles":{"worker":{"cpu":{"requests":cpu,"limits":cpu}}}}),
    );
}

#[test]
fn w4_a_start_without_room_or_a_working_image_goes_back_to_todo_and_leaves_nothing() {
    let Some(cluster) = cluster_or_skip("workers::w4") else {
        return;
    };
    let _alone = claude_sessions_lock();
    let api = Api::open(&cluster);
    let crew = Crew::start(&api, "e2e-w4");
    let task = crew.enqueue("one");
    let image = kubectl(
        &cluster,
        &[
            "get",
            "daemontemplate",
            "default",
            "-o",
            "jsonpath={.spec.image}",
        ],
    );
    let tried = catch_unwind(AssertUnwindSafe(|| {
        no_node(&api, &crew, &task);
        full_quota_then_no_image(&api, &crew, &task);
    }));
    // The next test needs the template and the namespace as they were.
    worker_cpu(&api, "500m");
    patch_template(&api, json!({"image":image}));
    kubectl(
        &cluster,
        &["delete", "resourcequota", "full", "--ignore-not-found"],
    );
    if let Err(panic) = tried {
        resume_unwind(panic);
    }
}

/// A size no node has: the start ends for want of room, with no failed attempt.
fn no_node(api: &Api, crew: &Crew<'_>, task: &str) {
    worker_cpu(api, "64");
    crew.start_task(task);
    let cause = crew.sent_back(task, Duration::from_secs(150));
    assert_eq!(cause["no_room"], true, "{cause}");
    assert_eq!(cause["cause"], "worker.pod.no_node", "{cause}");
    api.until("the start's instance gone", RELEASED, || {
        crew.instances().is_empty().then_some(())
    });
    assert_eq!(crew.events("worker_no_room"), 1);
    assert_eq!(crew.events("worker_start_failed"), 0);
    worker_cpu(api, "500m");
}

/// A quota without room holds a start back; then the quota goes, and the template's image is one that does not exist. It is
/// changed while the start waits, because the coordinator's daemon takes the image too and is away from then on.
fn full_quota_then_no_image(api: &Api, crew: &Crew<'_>, task: &str) {
    let quota = |action: &[&str]| {
        kubectl(&api.cluster, action);
    };
    quota(&["create", "quota", "full", "--hard=pods=1"]);
    crew.start_task(task);
    let cause = crew.sent_back(task, Duration::from_secs(150));
    assert_eq!(cause["no_room"], true, "{cause}");
    assert_eq!(cause["cause"], "worker.pod.quota", "{cause}");
    api.until("the start's instance gone", RELEASED, || {
        crew.instances().is_empty().then_some(())
    });

    crew.start_task(task);
    api.until("the start that waits", Duration::from_secs(30), || {
        (crew.instances().len() == 1).then_some(())
    });
    patch_template(api, json!({"image":"micold-daemon:does-not-exist"}));
    quota(&["delete", "resourcequota", "full"]);
    let mut seen = BTreeSet::new();
    let cause = api.until("the start failed", Duration::from_secs(420), || {
        let now = crew.instances();
        assert!(now.len() <= 1, "two instances at once: {now:?}");
        seen.extend(now);
        let row = crew.task(task)?;
        (row["phase"] == "todo" && row["start_cause"]["no_room"] == false)
            .then(|| row["start_cause"].clone())
    });
    assert_eq!(seen.len(), 3, "one instance after another: {seen:?}");
    assert!(
        cause["cause"]
            .as_str()
            .is_some_and(|c| c.starts_with("worker.pod.")),
        "{cause}"
    );
    for instance in &seen {
        let daemon = instance.strip_prefix("micold-").unwrap_or(instance);
        crew.gone(daemon, RELEASED);
    }
}
