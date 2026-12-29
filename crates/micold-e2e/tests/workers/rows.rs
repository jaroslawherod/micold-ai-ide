//! W1 to W8 of specs/2915-worker-pods/quickstart.md B, and W9 of BUG-2995
//! (specs/2814-kanban-phase-capacity/bugs/BUG-2995.md).

use std::collections::BTreeSet;
use std::panic::{catch_unwind, resume_unwind, AssertUnwindSafe};
use std::time::Duration;

use micold_e2e::fleet::cluster::Cluster;
use micold_e2e::fleet::daemons;
use micold_e2e::platform::env::cluster_or_skip;
use micold_e2e::platform::mcp_tools::{binding_files_in, on_daemon};
use serde_json::{json, Value};

use crate::crew::{delete, kubectl, Crew, TOKEN};
use crate::support::{claude_sessions_lock, ok, tools_in, Api, IDENTITY};

/// How long a worker may take from its start until its session runs (US1.2).
pub(crate) const STARTS: Duration = Duration::from_secs(180);
/// How long a released pod may take until nothing of it is left (US2.1).
pub(crate) const RELEASED: Duration = Duration::from_secs(60);
/// How long a worker may take from the loss of its pod until its conversation goes on (US5.1).
pub(crate) const RESUMED: Duration = Duration::from_secs(240);
/// How long the loss of a worker's volume may take until it is told (US5.2).
const LOST: Duration = Duration::from_secs(300);
/// Longer than the driver waits for the session of a pod that is back before it calls it ended.
const SETTLED: Duration = Duration::from_secs(75);
/// How long the others may take to answer while one worker is out of memory (US5.4).
const ANSWERED: Duration = Duration::from_secs(30);

/// The pull request that W2 has merged by a person.
const MERGED_PR: u64 = 2915;

/// Leaves a file in the worktree that is in no commit.
pub(crate) const DRAFT: &str = "echo kept-words >draft.txt && echo made";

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
    let third = crew.runs(&before, Duration::from_secs(240));
    merged_on_github(&crew, &tasks[2], &third);
}

/// The worker of `task` on `daemon` reports a pull request: its pod goes while that waits for its review and its claim
/// stays (#2968 US2). Once somebody merged it on GitHub the claim goes too, with no call of the coordinator.
fn merged_on_github(crew: &Crew<'_>, task: &str, daemon: &str) {
    let api = crew.api;
    let is = |state: &str| {
        let script = json!({"repo":"octo/repo","number":MERGED_PR,"state":state,"head":"h1",
            "checks":[{"name":"build","conclusion":"SUCCESS"}]});
        api.fake_control("/__pr", Some(&script));
    };
    let reached = |phase: &str| {
        api.until(phase, Duration::from_secs(90), || {
            (crew.task(task)?["phase"] == phase).then_some(())
        });
    };
    let selector = format!("micold.dev/daemon={daemon}");
    let of_worker = |kind: &str| {
        let ask = ["get", kind, "-l", &selector, "-o", "name"];
        kubectl(&api.cluster, &ask)
    };
    assert!(crew.pod(daemon).is_some(), "it works in its pod");
    is("OPEN");
    let binding = binding_files_in(&api.cluster, daemon).remove(0);
    let (worker, forward) = tools_in(&api.cluster, api, daemon, &binding);
    worker.call("record_plan", json!({"plan":"say hello"}));
    worker.call("report_pr", json!({"number":MERGED_PR}));
    drop((worker, forward));
    reached("review_ship");
    api.until("its pod gone while it waits", RELEASED, || {
        of_worker("pods").is_empty().then_some(())
    });
    assert_eq!(
        crew.task(task).expect("the task")["phase"],
        "review_ship",
        "it still waits"
    );
    assert!(!of_worker("pvc").is_empty(), "its claim stays");
    is("MERGED");
    // Its worker comes back to hand off (#3159).
    reached("handoff");
    api.until("its pod back to hand off", RELEASED, || {
        (!of_worker("pods").is_empty()).then_some(())
    });
    let binding = api.until("its binding file", RELEASED, || {
        binding_files_in(&api.cluster, daemon).into_iter().next()
    });
    let (worker, forward) = tools_in(&api.cluster, api, daemon, &binding);
    let answers = json!({"prs_merged":true,"issue":"none"});
    worker.call(
        "report_done",
        json!({"outcome":"succeeded","body":"handed off","handoff":answers}),
    );
    drop((worker, forward));
    reached("done");
    crew.gone(daemon, RELEASED);
}

/// A place for the coordinator and one worker, so that the one a finished worker gives back is the one there is (#2968).
#[test]
fn w3_unsaved_work_takes_no_place_and_comes_back_until_the_owner_discards_it() {
    let Some(cluster) = cluster_or_skip("workers::w3") else {
        return;
    };
    let _alone = claude_sessions_lock();
    let api = Api::open(&cluster);
    let crew = Crew::start(&api, "e2e-w3");
    patch_template(&api, json!({"maxInstances":2}));
    let tried = catch_unwind(AssertUnwindSafe(|| put_away_and_back(&api, &crew)));
    // The next test needs its three places.
    patch_template(&api, json!({"maxInstances":3}));
    if let Err(panic) = tried {
        resume_unwind(panic);
    }
}

fn put_away_and_back(api: &Api, crew: &Crew<'_>) {
    let [task, next] = ["one", "two"].map(|t| crew.enqueue(t));
    let (unit, daemon) = crew.run_task(&task, STARTS);
    let conversation = crew.conversation(&daemon);
    let made = crew.in_worktree(&daemon, DRAFT);
    assert!(made.contains("made"), "{made}");
    assert_eq!(crew.refused(&next).0, "no_capacity");
    // The room there was when the tasks were queued is told; no more is while that is unread.
    crew.read_all();
    crew.tools.call("close_unit", json!({"session":unit}));

    let row = |what: &str, within: Duration, holds: &dyn Fn(&Value) -> bool| {
        api.until(what, within, || {
            let mut rows = crew.children().into_iter();
            rows.find(|c| c["pod"].to_string().contains("draft.txt") && holds(c))
        })
    };
    // SC-001: within two minutes; the claim stays.
    let kept = row("no pod, its files kept", Duration::from_secs(120), &|c| {
        c["pod"]["state"] == "kept" && c["pod"]["without_pod"].is_object()
    });
    assert_eq!(kept["pod"]["can_discard"], true, "{kept}");
    api.until("the coordinator told", Duration::from_secs(30), || {
        (crew.events("worker_kept") == 1).then_some(())
    });
    let selector = format!("micold.dev/daemon={daemon}");
    let of_worker = |kind: &str| {
        let ask = ["get", kind, "-l", &selector, "-o", "name"];
        kubectl(&api.cluster, &ask)
    };
    api.until("its pod gone", RELEASED, || {
        of_worker("pods").is_empty().then_some(())
    });
    assert!(!of_worker("pvc").is_empty(), "its claim stays");

    // FR-005: the place is free once the listener has said that the pod is gone and the orchestrator has read that,
    // each at a look of its own. The coordinator is told then, and its start is not refused.
    api.until("the free place told", Duration::from_secs(60), || {
        (crew.events("capacity_free") > 0).then_some(())
    });
    assert_eq!(crew.events("capacity_free"), 1);
    // Its place runs another worker. **Start session** then waits for one, with no further call.
    let (second, other) = crew.run_task(&next, STARTS);
    let ask = |request: Value| {
        let reply = api.connect().ask(request).expect("the owner's request");
        ok(reply, "the owner's request")
    };
    ask(json!({"type":"start_worker_session","unit":kept["unit"]}));
    row("it waits for room", Duration::from_secs(30), &|c| {
        c["pod"]["without_pod"]["coming_back"] == "waiting_for_room"
    });
    assert!(of_worker("pods").is_empty(), "never above the limit");
    crew.tools.call("close_unit", json!({"session":second}));
    crew.gone(&other, RELEASED);
    api.until("its conversation on its files", RESUMED, || {
        (crew.pod(&daemon).is_some() && crew.resumed(&daemon, &conversation)).then_some(())
    });
    let draft = crew.in_worktree(&daemon, "cat draft.txt");
    assert_eq!(draft.trim(), "kept-words", "on {daemon}");

    let discard =
        |seen: &str| ask(json!({"type":"discard_worker_pod","unit":kept["unit"],"seen":seen}));
    let asked = discard("");
    assert_eq!(asked["type"], "loss_confirmation", "{asked}");
    assert!(asked.to_string().contains("draft.txt"), "{asked}");
    let digest = asked["workers"][0]["digest"].as_str().expect("a digest");
    let done = discard(digest);
    assert_ne!(done["type"], "loss_confirmation", "{done}");
    crew.gone(&daemon, RELEASED);
}

/// Changes the template of the release.
pub(crate) fn patch_template(api: &Api, spec: Value) {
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

/// The image of the release's template.
fn template_image(cluster: &Cluster) -> String {
    let image = "jsonpath={.spec.image}";
    kubectl(cluster, &["get", "daemontemplate", "default", "-o", image])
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
    let image = template_image(&cluster);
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

/// A worker at work, as the board and the cluster have it before something happens to its pod.
pub(crate) struct AtWork {
    task: String,
    pub(crate) daemon: String,
    pub(crate) pod: String,
    pub(crate) conversation: String,
    pub(crate) child: Value,
    item: Value,
}

/// Starts a worker with a conversation to go on with and a draft in its worktree.
pub(crate) fn at_work(crew: &Crew<'_>) -> AtWork {
    let task = crew.enqueue("one");
    let (_, daemon) = crew.run_task(&task, STARTS);
    let conversation = crew.conversation(&daemon);
    let made = crew.in_worktree(&daemon, DRAFT);
    assert!(made.contains("made"), "{made}");
    let what = "the worker shown as running";
    let (child, item) = crew.api.until(what, Duration::from_secs(30), || {
        let (child, item) = (crew.child()?, crew.task(&task)?);
        let runs = child["pod"]["state"] == "running" && item["session"].is_string();
        runs.then_some((child, item))
    });
    let pod = crew.pod(&daemon).expect("the worker's pod");
    AtWork {
        task,
        daemon,
        pod,
        conversation,
        child,
        item,
    }
}

/// Waits until `worker` is in another pod and its conversation goes on there, over its draft.
fn goes_on(crew: &Crew<'_>, worker: &AtWork) {
    let (daemon, conversation) = (&worker.daemon, &worker.conversation);
    let what = format!("{conversation} to go on in another pod than {}", worker.pod);
    crew.api.until(&what, RESUMED, || {
        let pod = crew.pod(daemon)?;
        let resumed = pod != worker.pod && crew.resumed(daemon, conversation);
        (resumed && crew.child()?["state"] == "working").then_some(())
    });
    let draft = crew.in_worktree(daemon, "cat draft.txt");
    assert_eq!(draft.trim(), "kept-words", "on {daemon}");
    untouched(crew, worker);
}

/// `worker` is the one it was: on its daemon, with its session and its item.
fn untouched(crew: &Crew<'_>, worker: &AtWork) {
    let child = crew.child().expect("one child");
    assert_eq!(child["state"], "working", "{child}");
    for field in ["unit", "session", "pod"] {
        assert_eq!(child[field], worker.child[field], "{field} of {child}");
    }
    let item = crew.task(&worker.task).expect("the item");
    for field in ["phase", "unit", "session", "blocks", "start_cause"] {
        assert_eq!(item[field], worker.item[field], "{field} of {item}");
    }
    assert_eq!(crew.workers(), std::slice::from_ref(&worker.daemon));
    assert_eq!(crew.instances().len(), 1);
}

/// None of `events` is told.
fn untold(crew: &Crew<'_>, events: &[&str]) {
    for event in events {
        assert_eq!(crew.events_of_type(event), 0, "{event}");
    }
}

#[test]
fn w5_a_worker_whose_pod_is_deleted_goes_on_with_its_files_and_its_conversation() {
    let Some(cluster) = cluster_or_skip("workers::w5") else {
        return;
    };
    let _alone = claude_sessions_lock();
    let api = Api::open(&cluster);
    let crew = Crew::start(&api, "e2e-w5");
    let worker = at_work(&crew);
    delete(&cluster, "pods", &worker.daemon);
    goes_on(&crew, &worker);
    // And it stays: a session that is not back in time is an end, which the driver tells late.
    std::thread::sleep(SETTLED);
    untouched(&crew, &worker);
    untold(
        &crew,
        &[
            "worker_lost",
            "worker_unreachable",
            "worker_start_failed",
            "worker_interrupted",
        ],
    );
}

#[test]
fn w6_a_worker_whose_volume_is_deleted_is_lost_told_once_and_leaves_nothing() {
    let Some(cluster) = cluster_or_skip("workers::w6") else {
        return;
    };
    let _alone = claude_sessions_lock();
    let api = Api::open(&cluster);
    let crew = Crew::start(&api, "e2e-w6");
    let AtWork { task, daemon, .. } = at_work(&crew);
    let coordinator = crew.pod(&crew.daemon).expect("the coordinator's pod");

    delete(&cluster, "pods,persistentvolumeclaims", &daemon);
    api.until("the worker shown as lost", LOST, || {
        let (child, item) = (crew.child()?, crew.task(&task)?);
        let blocks = item["blocks"].as_array()?;
        let lost = blocks.iter().any(|b| b["cause"] == "workspace_lost");
        (lost && child["state"] == "stopped").then_some(())
    });
    api.until("the coordinator told", ANSWERED, || {
        (crew.events("worker_lost") == 1).then_some(())
    });
    crew.gone(&daemon, RELEASED);
    // No later look tells it again or makes the pod again on an empty volume.
    std::thread::sleep(Duration::from_secs(30));
    assert_eq!(crew.events("worker_lost"), 1);
    assert_eq!(crew.instances(), Vec::<String>::new());
    let item = crew.task(&task).expect("the item");
    assert_eq!(item["blocks"][0]["cause"], "workspace_lost", "{item}");
    assert_eq!(crew.pod(&crew.daemon), Some(coordinator));
}

/// How often the container of `daemon` was started again.
pub(crate) fn restarts(crew: &Crew<'_>, daemon: &str) -> u32 {
    let count = daemons::status(&crew.api.cluster, daemon, "restartCount");
    count.ok().and_then(|n| n.parse().ok()).unwrap_or(0)
}

/// Fills the memory of the pod it runs in: `tail` keeps a line until it ends, and this one never does.
pub(crate) const FILLS_MEMORY: &str = "(tail /dev/zero >/dev/null 2>&1 &)";

/// Whether the kernel ended something on `daemon` for want of memory: one process, or its container.
pub(crate) fn ran_out(crew: &Crew<'_>, daemon: &str) -> bool {
    let events = "cat /sys/fs/cgroup/memory.events";
    let killed = on_daemon(&crew.api.cluster, daemon, events)
        .lines()
        .filter_map(|l| l.strip_prefix("oom_kill "))
        .any(|n| n.trim() != "0");
    killed || restarts(crew, daemon) > 0
}

/// Whether the worker on `daemon` runs after [`ran_out`], with `conversation` where its container started again.
pub(crate) fn is_back(crew: &Crew<'_>, daemon: &str, conversation: &str) -> bool {
    let ran = restarts(crew, daemon) == 0 || crew.resumed(daemon, conversation);
    ran && binding_files_in(&crew.api.cluster, daemon).len() == 1
}

#[test]
fn w7_a_worker_that_fills_its_memory_interrupts_only_itself() {
    let Some(cluster) = cluster_or_skip("workers::w7") else {
        return;
    };
    let _alone = claude_sessions_lock();
    let api = Api::open(&cluster);
    let crew = Crew::start(&api, "e2e-w7");
    let tasks = ["one", "two"].map(|t| crew.enqueue(t));
    let (_, hungry) = crew.run_task(&tasks[0], STARTS);
    let (unit, other) = crew.run_task(&tasks[1], STARTS);
    let conversation = crew.conversation(&hungry);
    let limit = on_daemon(&cluster, &hungry, "cat /sys/fs/cgroup/memory.max");
    assert_eq!(limit.trim(), "1610612736", "the worker entry's memory");
    let beside = [&crew.daemon, &other].map(|d| (d, crew.pod(d), binding_files_in(&cluster, d)));

    crew.in_worktree(&hungry, FILLS_MEMORY);
    let answers = || {
        let asked = std::time::Instant::now();
        crew.tools.call("list_sessions", json!({}));
        crew.tools
            .call("read_session_output", json!({"session":unit}));
        assert!(asked.elapsed() < ANSWERED, "{:?}", asked.elapsed());
    };
    api.until(
        "the limit to end what filled it",
        Duration::from_secs(120),
        || {
            answers();
            ran_out(&crew, &hungry).then_some(())
        },
    );
    answers();
    for (daemon, pod, sessions) in beside {
        assert!(
            pod.is_some() && crew.pod(daemon) == pod,
            "{daemon}: {pod:?}"
        );
        assert_eq!(restarts(&crew, daemon), 0, "{daemon}");
        assert_eq!(binding_files_in(&cluster, daemon), sessions, "{daemon}");
    }
    // Whether the kernel ended the one process or the whole container, the worker goes on.
    api.until("the hungry worker to go on", RESUMED, || {
        is_back(&crew, &hungry, &conversation).then_some(())
    });
    assert_eq!(crew.events("worker_lost"), 0);
}

#[test]
fn w8_a_new_image_and_a_lost_coordinator_leave_the_worker_its_work() {
    let Some(cluster) = cluster_or_skip("workers::w8") else {
        return;
    };
    let _alone = claude_sessions_lock();
    let api = Api::open(&cluster);
    let image = template_image(&cluster);
    // The crew is gone again when the image is put back, so that nothing of it rolls once more.
    let tried = catch_unwind(AssertUnwindSafe(|| {
        lost_coordinator_then_new_image(&api, &image);
    }));
    patch_template(&api, json!({"image":image}));
    if let Err(panic) = tried {
        resume_unwind(panic);
    }
}

/// The coordinator's pod and volume go: its next session is told of the worker, which is not touched.
/// Then every pod is made again with another name of the same image, and the worker goes on in its own.
fn lost_coordinator_then_new_image(api: &Api, image: &str) {
    let cluster = &api.cluster;
    let mut crew = Crew::start(api, "e2e-w8");
    let worker = at_work(&crew);

    delete(cluster, "pods,persistentvolumeclaims", &crew.daemon);
    crew.moves();
    let briefing = crew.runtime()["briefing"].to_string();
    let running = briefing.split_once("These units are running");
    let running = running.expect(&briefing).1;
    let line = format!("- {IDENTITY} in worktree ");
    assert!(running.contains(&line), "{briefing}");
    assert_eq!(crew.pod(&worker.daemon).as_ref(), Some(&worker.pod));
    assert_eq!(restarts(&crew, &worker.daemon), 0);
    untouched(&crew, &worker);
    untold(&crew, &["worker_lost", "worker_unreachable"]);

    let renamed = image
        .strip_prefix("docker.io/library/")
        .map_or_else(|| format!("docker.io/library/{image}"), str::to_owned);
    patch_template(api, json!({"image":renamed}));
    goes_on(&crew, &worker);
}

/// #2995 FR-037, SC-012: a pod that is deleted in the middle of its worker's turn. The CLI here is signed
/// out and ends every turn at once, so it is stopped in its tracks before it reads the prompt.
#[test]
fn w9_a_worker_that_a_restart_cuts_off_in_its_turn_is_shown_and_told_once() {
    let Some(cluster) = cluster_or_skip("workers::w9") else {
        return;
    };
    let _alone = claude_sessions_lock();
    let api = Api::open(&cluster);
    let crew = Crew::start(&api, "e2e-w9");
    let worker = at_work(&crew);
    let shown = |what: &str, within, holds: &dyn Fn(&Value) -> bool| {
        api.until(what, within, || {
            holds(&crew.worker(&worker.task)?).then_some(())
        });
    };
    let told = || crew.events("worker_interrupted");
    let send = || {
        let on = json!({"session":worker.child["session"],"text":"go on"});
        crew.tools.call("send_session_input", on);
    };
    let soon = Duration::from_secs(60);

    crew.in_worktree(&worker.daemon, "kill -STOP ${p#/proc/}");
    send();
    shown("the worker in its turn", soon, &|w| w["state"] == "working");
    assert_eq!(told(), 0);
    delete(&cluster, "pods", &worker.daemon);
    goes_on(&crew, &worker);
    shown("the worker cut off", soon, &|w| {
        w["interrupted"] == true && w["state"] == "idle"
    });
    api.until("the event", soon, || (told() > 0).then_some(()));
    std::thread::sleep(SETTLED);
    assert_eq!(told(), 1);
    untouched(&crew, &worker);
    untold(&crew, &["worker_lost", "worker_unreachable"]);

    send();
    shown("the worker sent on", soon, &|w| w["interrupted"] == false);
}
