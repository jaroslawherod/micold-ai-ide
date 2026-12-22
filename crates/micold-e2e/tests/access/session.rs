//! A project with its access configured, and commands run as a session's AI CLI would run them: in
//! its directory, with its own environment. CI has no Claude sign-in, so no model runs them.

use micold_e2e::cluster::Cluster;
use micold_e2e::mcp_tools::in_container;
use serde_json::{json, Value};

use crate::rig::{Running, Worker};
use crate::support::{forget_tokens_of, map_project, ok, token_id, Api, IDENTITY};

/// The project's git author in these tests.
pub(crate) const AUTHOR: (&str, &str) = ("Grace Hopper", "grace@example.org");

/// Saves `author` as the project's git author, or clears it.
pub(crate) fn set_author(api: &Api, author: Option<(&str, &str)>) {
    let author = author.map_or(
        Value::Null,
        |(name, email)| json!({"name": name, "email": email}),
    );
    ok(
        api.connect()
            .ask(
                json!({"type":"update_project","project":IDENTITY,"patch":{"git_identity":author}}),
            )
            .expect("update_project"),
        "the project's git author",
    );
}

/// Saves `value` as the only token of the owner `octo`, under `name`, and maps the project to it.
pub(crate) fn set_token(api: &Api, name: &str, value: &str) {
    let mut ws = api.connect();
    forget_tokens_of(api, &mut ws, "octo");
    ok(
        ws.ask(json!({"type":"add_github_token","name":name,"value":value,"owner":"octo"}))
            .expect("add_github_token"),
        "add_github_token",
    );
    let listed = ok(
        ws.ask(json!({"type":"list_github_tokens"}))
            .expect("list_github_tokens"),
        "list_github_tokens",
    );
    map_project(&mut ws, IDENTITY, &token_id(&listed, name));
}

/// Leaves the project with no token: none of its owner, none mapped.
pub(crate) fn clear_token(api: &Api) {
    let mut ws = api.connect();
    forget_tokens_of(api, &mut ws, "octo");
    ok(
        ws.ask(json!({"type":"update_project","project":IDENTITY,"patch":{"token":null}}))
            .expect("update_project"),
        "no token",
    );
}

/// Seconds since the epoch: what makes this run's names its own.
pub(crate) fn stamp() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("a clock past 1970")
        .as_secs()
}

/// A task of the project `repo` in `coordinator`'s queue: its id.
pub(crate) fn enqueue(coordinator: &Running<'_>, title: &str) -> String {
    coordinator.tools.call(
        "enqueue_task",
        json!({"project":"repo","title":title,"brief":"say hello"}),
    )["id"]
        .as_str()
        .expect("a task id")
        .to_owned()
}

/// Runs the shell line in `$LINE` in the directory and with the environment of the AI CLI that was
/// given the binding file `$BINDING`, and prints `rc=<exit code>` after its output.
const AS_THE_CLI: &str = r#"
import os, subprocess, sys
binding, line = sys.argv[1], sys.argv[2]
for pid in filter(str.isdigit, os.listdir("/proc")):
    try:
        argv = open(f"/proc/{pid}/cmdline", "rb").read().split(b"\0")
        if b"--mcp-config" not in argv or binding.encode() not in argv:
            continue
        pairs = open(f"/proc/{pid}/environ", "rb").read().split(b"\0")
        env = dict(p.split(b"=", 1) for p in pairs if b"=" in p)
        cwd = os.readlink(f"/proc/{pid}/cwd")
    except OSError:
        continue
    done = subprocess.run(["sh", "-c", line], cwd=cwd, env=env, stdin=subprocess.DEVNULL,
                          stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
    sys.stdout.write(done.stdout.decode(errors="replace"))
    print(f"\nrc={done.returncode}")
    sys.exit()
print("no AI CLI has this binding file")
"#;

/// What `line` printed in `worker`'s session, and whether it succeeded.
pub(crate) fn run_in(cluster: &Cluster, worker: &Worker, line: &str) -> (bool, String) {
    let quoted = line.replace('\'', r"'\''");
    let script = format!(
        "python3 - '{}' '{quoted}' <<'PY'\n{AS_THE_CLI}\nPY",
        worker.binding
    );
    let printed = in_container(cluster, &worker.container, &script);
    let printed = printed.trim_end();
    let (text, code) = printed
        .rsplit_once("\nrc=")
        .unwrap_or_else(|| panic!("`{line}` did not run: {printed}"));
    (code == "0", text.trim().to_owned())
}

/// The `token.handed` rows of the orchestrator's audit log, as `(actor, token name, project)`.
pub(crate) fn handed(cluster: &Cluster) -> Vec<(String, String, String)> {
    let out = cluster
        .kubectl([
            "exec",
            "micold-postgres-0",
            "-c",
            "postgres",
            "--",
            "psql",
            "-U",
            "micold",
            "-d",
            "micold",
            "-tAF",
            "|",
            "-c",
            "SELECT actor, target, detail FROM audit_log WHERE action = 'token.handed' ORDER BY seq",
        ])
        .output()
        .expect("kubectl exec into postgres");
    assert!(
        out.status.success(),
        "the audit log: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter_map(|line| {
            let mut fields = line.splitn(3, '|').map(str::to_owned);
            Some((fields.next()?, fields.next()?, fields.next()?))
        })
        .collect()
}
