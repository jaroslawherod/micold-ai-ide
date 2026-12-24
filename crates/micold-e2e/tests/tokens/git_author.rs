//! A project's git author, end to end (#2261, US3, FR-008, SC-002): the author set through the
//! orchestrator API (the call Settings makes) is the author and committer of a terminal session's
//! commit, and once it is cleared a new session's commit is refused with
//! `MICOLD_GIT_IDENTITY_MISSING` set. The kind daemon image has no machine git identity (no
//! `/etc/gitconfig`, no `GIT_CONFIG_*` in `deploy/environments/e2e/tokens.yaml`), which the first session asserts so an
//! image that gains one fails loudly instead of voiding the refusal.

use std::time::Duration;

use base64::Engine as _;
use micold_e2e::fleet::cluster::Cluster;
use micold_e2e::platform::env::cluster_or_skip;
use serde_json::{json, Value};

use crate::relay::in_daemon;
use crate::support::{cloned_project, ok, Api, DAEMONS, IDENTITY};

const NAME: &str = "Ada Lovelace";
const EMAIL: &str = "ada@example.org";
const URL: &str = "https://github.com/octo/repo";

/// Ends what the test started, passed or not: `tokens` tests share the first daemon and this project, so
/// its author is cleared and its sessions are ended (shape of `mcp_structured.rs`'s `Ending`).
struct Cleanup<'a> {
    api: &'a Api,
    daemon: String,
    ids: Vec<String>,
}

impl Drop for Cleanup<'_> {
    fn drop(&mut self) {
        let mut ws = self.api.connect();
        let cleared = ws
            .ask(json!({"type":"update_project","project":IDENTITY,"patch":{"git_identity":null}}));
        if !std::thread::panicking() {
            ok(cleared.expect("update_project"), "clear the author");
        }
        for id in &self.ids {
            let reply = ws.ask(json!({"type":"end_session","daemon":self.daemon,"session":id}));
            if !std::thread::panicking() {
                ok(reply.expect("end_session"), "end_session");
            }
        }
    }
}

/// Starts a terminal session in the project root, types `line` (which writes to `$OUT`) and returns
/// what it wrote to `/tmp/git-author-<n>`. The line writes a temp file and `mv`s it, so the poll
/// never reads half a result.
fn run_in_session(
    api: &Api,
    cluster: &Cluster,
    cleanup: &mut Cleanup,
    project: &str,
    n: u32,
    line: &str,
) -> String {
    let mut ws = api.connect();
    let created = ok(
        ws.ask(
            json!({"type":"create_session","daemon":cleanup.daemon,"project":project,
            "location":format!("{project}#"),"kind":"terminal"}),
        )
        .expect("create_session"),
        "create_session",
    );
    assert_eq!(created["type"], "session_created", "{created}");
    let session = created["session"]
        .as_str()
        .expect("a session id")
        .to_owned();
    cleanup.ids.push(session.clone());
    let opened = ok(
        ws.ask(json!({"type":"open_terminal","daemon":cleanup.daemon,"session":session}))
            .expect("open_terminal"),
        "open_terminal",
    );
    assert_eq!(opened["type"], "terminal_opened", "{opened}");
    let out = format!("/tmp/git-author-{n}");
    let typed = format!("{{ {line}; }} > {out}.tmp 2>&1; mv {out}.tmp {out}\n");
    ws.tell(json!({
        "type":"terminal_input","session":session,"serial":1,
        "data":base64::engine::general_purpose::STANDARD.encode(typed),
    }))
    .expect("terminal_input");
    api.until_explained(
        "the terminal line's result",
        Duration::from_secs(60),
        || api.diagnostics(),
        || {
            let text = in_daemon(cluster, &format!("cat {out} 2>/dev/null"));
            (!text.trim().is_empty()).then(|| text.trim().to_owned())
        },
    )
}

fn update_author(ws: &mut micold_e2e::platform::ws::Ws, author: Value) -> Value {
    ok(
        ws.ask(json!({"type":"update_project","project":IDENTITY,"patch":{"git_identity":author}}))
            .expect("update_project"),
        "update_project",
    )
}

fn listed_author(reply: &Value) -> Value {
    reply["projects"]
        .as_array()
        .and_then(|rows| rows.iter().find(|p| p["identity"] == IDENTITY))
        .map_or(Value::Null, |p| p["git_identity"].clone())
}

#[test]
fn a_session_commits_as_the_projects_git_author_and_is_refused_once_it_is_cleared() {
    let Some(cluster) = cluster_or_skip("tokens::git_author") else {
        return;
    };
    cluster
        .wait_ready(Duration::from_secs(180))
        .expect("the orchestrator pod is Ready");
    let api = Api::open(&cluster);
    let mut ws = api.connect();
    let daemon = DAEMONS[0].to_owned();
    api.wait_online(&daemon, Duration::from_secs(120));
    let project = cloned_project(&api, &mut ws, &daemon, URL);
    let mut cleanup = Cleanup {
        api: &api,
        daemon: daemon.clone(),
        ids: Vec::new(),
    };
    // A rerun on a reused cluster must not pass on an earlier run's files or author.
    in_daemon(&cluster, "rm -f /tmp/git-author-*");
    update_author(&mut ws, Value::Null);

    // Precondition: no machine identity resolves in the project root, so the refusal below is the
    // orchestrator's author guard and nothing else.
    let none = run_in_session(
        &api,
        &cluster,
        &mut cleanup,
        &project,
        0,
        "echo \"name=[$(git config --get user.name)] email=[$(git config --get user.email)]\"",
    );
    assert_eq!(
        none,
        "name=[] email=[]",
        "the daemon image gained a git identity, so the refusal cannot be proven: {}",
        api.diagnostics()
    );

    // US3 s1: set the author (the form's call), commit, read the commit.
    let set = update_author(&mut ws, json!({"name":NAME,"email":EMAIL}));
    assert_eq!(
        listed_author(&set),
        json!({"name":NAME,"email":EMAIL}),
        "{set}"
    );
    let committed = run_in_session(
        &api,
        &cluster,
        &mut cleanup,
        &project,
        1,
        "git commit --allow-empty -qm author-set && git log -1 --format='%an|%ae|%cn|%ce'",
    );
    assert_eq!(
        committed,
        format!("{NAME}|{EMAIL}|{NAME}|{EMAIL}"),
        "{}",
        api.diagnostics()
    );

    // US3 s2: clear it; a new session's commit is refused and creates nothing.
    let cleared = update_author(&mut ws, Value::Null);
    assert_eq!(listed_author(&cleared), Value::Null, "{cleared}");
    let refused = run_in_session(
        &api,
        &cluster,
        &mut cleanup,
        &project,
        2,
        "git commit --allow-empty -qm author-cleared >/dev/null 2>&1; rc=$?; \
         m=unset; [ -n \"$MICOLD_GIT_IDENTITY_MISSING\" ] && m=set; \
         echo \"rc=$rc missing=$m head=$(git log -1 --format=%an)\"",
    );
    assert!(
        refused.starts_with("rc=") && !refused.starts_with("rc=0 "),
        "the commit was not refused: {refused}"
    );
    assert!(
        refused.ends_with(&format!("missing=set head={NAME}")),
        "{refused}"
    );
}
