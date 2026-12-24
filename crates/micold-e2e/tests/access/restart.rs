//! US3 (T014): a worker's access outlives its daemon. The orchestrator's pod is deleted and
//! the daemons restart under a running worker, and the worker its daemon resumes passes every check
//! of `worker`; then the daemons' volumes are emptied too, and a worker started from the
//! orchestrator's records alone passes them. A daemon keeps its own configuration and link
//! certificate: with no certificate its pod does not start (BUG-2829).

use std::time::Duration;

use micold_e2e::fleet::cluster::Cluster;
use micold_e2e::fleet::daemons;
use micold_e2e::platform::env::cluster_or_skip;
use micold_e2e::platform::mcp_tools::on_daemon;
use micold_e2e::sessions::session_runner::{self, In};
use serde_json::json;

use crate::gh;
use crate::rig::{bindings, clone_on_both, end_workers, start_worker, Running, Worker};
use crate::session::{alone, enqueue, handed, run_in, set_author, set_token, stamp, AUTHOR};
use crate::support::{ready, restart_daemon, Api, DAEMONS, IDENTITY};
use crate::worker::missing_access;

/// Leaves the conversation the worker's CLI would have recorded, once its daemon has recorded the
/// session as running: a real CLI writes none before its first prompt is answered, and a session with
/// no conversation is not resumed (`tests/tokens/resume.rs`). The CLI's arguments name its id.
const SEED: &str = r#"
for p in /proc/[0-9]*; do
  args=$(tr '\0' '\n' <$p/cmdline 2>/dev/null)
  printf '%s\n' "$args" | grep -qxF -- "$BINDING" || continue
  id=$(printf '%s\n' "$args" | grep -x -A1 -e '--session-id' | tail -n1)
  key=$(readlink $p/cwd | sed 's/[^A-Za-z0-9]/-/g')
  grep -l '"was_running": *true' "$DATA"/sessions/*.json 2>/dev/null | xargs grep -l "$id" >/dev/null || exit
  dir="${CLAUDE_CONFIG_DIR:-$HOME/.claude}/projects/$key"
  mkdir -p "$dir"
  printf '%s\n' '{"type":"user","message":{"role":"user","content":"hello"}}' >"$dir/$id.jsonl"
  echo seeded
  exit
done
"#;

/// What a daemon has to resume its sessions from: what each record says of its run, the recorded
/// conversations, and the AI CLIs that run. No prompt, no token.
const RECORDED: &str = r#"
echo "--- session records ---"
for f in "$DATA"/sessions/*.json; do
  echo "$f"
  grep -oE '"(id|conversation|was_running|resume_attempts|dir|worktree|mode|transport)": *("[^"]*"|[a-z0-9]+)' "$f"
done
echo "--- conversations ---"
ls -l "${CLAUDE_CONFIG_DIR:-$HOME/.claude}"/projects/*/
echo "--- AI CLIs ---"
for p in /proc/[0-9]*; do
  tr '\0' '\n' <$p/cmdline 2>/dev/null | grep -qx -e '--mcp-config' && readlink $p/cwd
done
true
"#;

pub(crate) fn seed(api: &Api, worker: &Worker) {
    let script = format!(
        "BINDING='{}'; DATA={}\n{SEED}",
        worker.binding,
        daemons::data_dir(&worker.daemon)
    );
    api.until(
        "the worker's session to be recorded as running",
        Duration::from_secs(60),
        || (on_daemon(&api.cluster, &worker.daemon, &script).trim() == "seeded").then_some(()),
    );
}

/// Deletes the orchestrator's pod, restarts the daemons, whose own pods outlive it, and reaches the
/// new ones.
pub(crate) fn replace_the_processes(cluster: &Cluster) -> Api {
    cluster
        .delete_orchestrator_pod()
        .expect("delete the orchestrator pod");
    ready(cluster);
    let api = Api::open(cluster);
    for daemon in *DAEMONS {
        restart_daemon(&api, daemon);
        api.wait_online(daemon, Duration::from_secs(180));
    }
    gh::reaches_the_fake(cluster);
    api
}

/// A coordinator whose session went with its daemon's process: the client API its rig would remove
/// it over went with the orchestrator's pod, so it is removed over the new one. Only that removal is
/// left out: its port-forward is closed here.
pub(crate) fn forget(coordinator: Running<'_>, api: &Api) {
    let id = coordinator.made.id.clone();
    std::mem::forget(coordinator.made);
    let removed = api
        .connect()
        .ask(json!({"type":"remove_coordinator","coordinator":id}))
        .expect("remove_coordinator");
    assert_ne!(removed["type"], "error", "remove_coordinator: {removed}");
}

/// The session a daemon resumed for `worker`, in its directory `at`.
pub(crate) fn resumed(api: &Api, worker: &Worker, at: &str) -> Worker {
    let cluster = &api.cluster;
    let recorded = format!("DATA={}\n{RECORDED}", daemons::data_dir(&worker.daemon));
    api.until_explained(
        "the worker to be resumed by its daemon",
        Duration::from_secs(180),
        || {
            format!(
                "directory {at}\n{}\n{}",
                on_daemon(cluster, &worker.daemon, &recorded),
                api.diagnostics()
            )
        },
        || {
            bindings(cluster).into_iter().find_map(|(daemon, binding)| {
                let found = Worker {
                    unit: worker.unit.clone(),
                    daemon,
                    binding,
                };
                // Every AI CLI of the daemons is a candidate, also one that ends before it can run a
                // line (#2960): a resume that fails is started again. It is not the worker; look on.
                let binding = In::Binding(&found.binding);
                let ran = session_runner::try_run(cluster, &found.daemon, binding, "pwd -P");
                ran.is_ok_and(|(_, dir)| dir == at).then_some(found)
            })
        },
    )
}

#[test]
fn a_workers_access_outlives_its_daemons_pod_and_volume() {
    let Some(cluster) = cluster_or_skip("access::restart") else {
        return;
    };
    let _alone = alone();
    ready(&cluster);
    let first = Api::open(&cluster);
    clone_on_both(&first);
    let stamp = stamp();
    let (name, value) = (
        format!("restart-{stamp}"),
        format!("fake-good-restart-{stamp}"),
    );
    set_token(&first, &name, &value);
    set_author(&first, Some(AUTHOR));
    let coordinator = Running::start(&cluster, &first, &format!("restart-{stamp}"), &[IDENTITY]);
    let task = enqueue(&coordinator, &format!("restart {stamp}"));
    let worker = start_worker(&cluster, &first, &coordinator, &task);
    let (_, worktree) = run_in(&cluster, &worker, "pwd -P");
    seed(&first, &worker);

    // 1. The processes are replaced: the daemon resumes the worker, and its access with it.
    let api = replace_the_processes(&cluster);
    let resumed = resumed(&api, &worker, &worktree);
    assert_eq!(resumed.daemon, worker.daemon);
    let mut failed: Vec<String> = missing_access(&api, &cluster, &resumed, &value)
        .into_iter()
        .map(|f| format!("resumed worker: {f}"))
        .collect();
    forget(coordinator, &api);

    // 2. The daemons' volumes go too: but for each daemon's own configuration and link certificate,
    // what is left is what the orchestrator recorded.
    for daemon in *DAEMONS {
        let volume = daemons::volume_dir(daemon);
        on_daemon(
            &cluster,
            daemon,
            &format!("find {volume} -mindepth 2 -not -path '{volume}/enrollment/*' -delete"),
        );
    }
    let api = replace_the_processes(&cluster);
    clone_on_both(&api);
    let before = handed(&cluster).len();
    let coordinator = Running::start(&cluster, &api, &format!("anew-{stamp}"), &[IDENTITY]);
    let task = enqueue(&coordinator, &format!("anew {stamp}"));
    let worker = start_worker(&cluster, &api, &coordinator, &task);
    failed.extend(
        missing_access(&api, &cluster, &worker, &value)
            .into_iter()
            .map(|f| format!("new worker: {f}")),
    );
    let expected = (
        format!("coordinator:{}", coordinator.made.id),
        name,
        IDENTITY.to_owned(),
    );
    let entries = handed(&cluster).split_off(before);
    if !entries.contains(&expected) {
        failed.push(format!(
            "the audit log has no hand-over {expected:?}: {entries:?}"
        ));
    }
    end_workers(&coordinator, &[worker.unit]);
    assert!(
        failed.is_empty(),
        "{} checks failed:\n{}\n{}",
        failed.len(),
        failed.join("\n"),
        api.diagnostics()
    );
}
