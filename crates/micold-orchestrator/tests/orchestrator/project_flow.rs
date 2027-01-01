//! ci-reads: no test files
//!
//! The flow of a project in its settings (#3061 US3, FR-019 to FR-024): what `get_project_flow` answers,
//! over a real orchestrator, the flow program and the fake GitHub. That a viewer may ask is checked with
//! every other read in `ws_viewer.rs`.

use std::time::Instant;

use super::flow_start::{flow_of, publish, stored, write, FLOW, LIGHT};
use super::*;
use crate::ws_support::Ws;

const WORKER: &str = ".micold/prompts/worker.md";

/// The files of a default branch, whether the settings say it has flow files, and what its `worker.md` does.
type Case<'a> = (&'a [(&'a str, &'a str)], bool, &'a str);

/// Steps of the project's own around the light preset's, with each condition, and an action left out.
const OWN: &str = "framework = 1\npreset = \"light\"\n\
    [actions.check]\n\
    before = [{ run = \"make lint\", paths = [\"src/**\"], labels = [\"Docs\"], flow = \"default\" }]\n\
    replace = { run = \"make test\" }\n\
    [actions.review]\n\
    skip = \"Reviews happen on GitHub.\"\n";

fn program() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../flow/bin/micold-flow")
}

/// What the orchestrator says of the flow of `project`, as a client gets it.
async fn read_of(ws: &mut Ws, project: &str) -> Value {
    let ask = json!({"id": 7, "type": "get_project_flow", "project": project});
    let said = ws.ask(ask).await;
    assert_eq!(said["type"], "project_flow", "{said}");
    said["flow"].clone()
}

/// What `micold-flow show --json` says of the default branch of the harness repository.
fn shown(repos: &Path) -> Value {
    let copy = tempfile::tempdir().unwrap();
    let hub = repos.join("acme/a.git");
    git(copy.path(), &["clone", "-q", hub.to_str().unwrap(), "p"]);
    let out = std::process::Command::new("python3")
        .arg(program())
        .args(["show", "--json", "--root"])
        .arg(copy.path().join("p"))
        .output()
        .unwrap();
    serde_json::from_slice(&out.stdout)
        .unwrap_or_else(|_| panic!("{}", String::from_utf8_lossy(&out.stderr)))
}

/// The actions of `show`, with the fields that the settings have.
fn as_in_the_settings(shown: &Value) -> Value {
    let step = |step: &Value| {
        let mut made = json!({});
        for key in ["id", "name", "kind", "layer", "part"] {
            made[key] = step[key].clone();
        }
        for key in ["paths", "labels"] {
            made[key] = step["when"][key].clone();
        }
        match &step["when"]["flow"] {
            Value::Null => {}
            names @ Value::Array(_) => made["flow"] = names.clone(),
            name => made["flow"] = json!([name]),
        }
        made
    };
    let actions = shown["actions"].as_array().unwrap().iter();
    let actions = actions.map(|action| {
        let steps: Vec<Value> = action["steps"]
            .as_array()
            .unwrap()
            .iter()
            .map(step)
            .collect();
        let mut made =
            json!({"action": action["action"], "column": action["column"], "steps": steps});
        if !action["skipped"].is_null() {
            made["skipped"] = action["skipped"].clone();
        }
        made
    });
    Value::Array(actions.collect())
}

/// FR-019, FR-020, US3.1, US3.2, US3.4, US3.5: the settings have the actions that the `show` command has
/// for the same commit, and say whether the project has flow files and what its `worker.md` does.
#[tokio::test(flavor = "multi_thread")]
async fn the_settings_show_what_the_command_shows_of_the_same_files() {
    let (stand, _office) = Stand::with_office().await;
    let mut ws = stand.api.client().await;
    let replaces = "<!-- micold: replace -->\nYou work on {{ task }}.\n";
    const SPEC_KIT: &str = "framework = 1\npreset = \"spec-kit\"\n";
    const SKILL: &str = "---\nname: x\n---\nDo it.\n";
    // Built here: a literal path would read as this repository's own skill (documentation_is_not_read).
    let skills = [
        "analyze",
        "bugfix-patch",
        "bugfix-report",
        "bugfix-verify",
        "clarify",
        "converge",
        "implement",
        "plan",
        "specify",
        "tasks",
        "tdd-plan",
        "tdd-run",
        "tdd-verify",
    ]
    .map(|step| format!(".claude/skills/speckit-{step}/SKILL.md"));
    let mut spec_kit = vec![(FLOW, SPEC_KIT)];
    spec_kit.extend(skills.iter().map(|path| (path.as_str(), SKILL)));
    let cases: [Case; 6] = [
        (&spec_kit, true, "none"),
        (&[("src/main.rs", "fn main() {}\n")], false, "none"),
        (&[(FLOW, LIGHT)], true, "none"),
        (&[(FLOW, OWN)], true, "none"),
        (
            &[(FLOW, LIGHT), (WORKER, "Speak plainly.\n")],
            true,
            "addition",
        ),
        (&[(WORKER, replaces)], false, "replacement"),
    ];
    for (files, has_files, worker_prompt) in cases {
        let commit = stand.has_flow(files);
        let flow = read_of(&mut ws, A).await;
        let show = shown(stand.listener.hub.path());
        assert_eq!(flow["kind"], "combined", "{files:?}: {flow}");
        assert_eq!(flow["commit"], commit, "{files:?}");
        assert_eq!(flow["repository"], "a", "{files:?}");
        assert_eq!(flow["has_files"], has_files, "{files:?}");
        assert_eq!(flow["worker_prompt"], worker_prompt, "{files:?}");
        assert_eq!(flow["worker_prompt"], show["worker_prompt"], "{files:?}");
        assert_eq!(flow["warnings"], show["warnings"], "{files:?}");
        assert_eq!(flow["actions"], as_in_the_settings(&show), "{files:?}");
        assert_eq!(flow["flows"], show["flows"], "{files:?}");
    }
    // The replacement leaves the hand-off alone.
    let flow = read_of(&mut ws, A).await;
    let actions = flow["actions"].as_array().unwrap();
    let with_steps = actions.iter().filter(|a| a["steps"] != json!([]));
    let with_steps: Vec<&Value> = with_steps.map(|a| &a["action"]).collect();
    assert_eq!(with_steps, [&json!("hand-off")]);
}

/// FR-021, US3.3: every folder of mistakes gives the settings the commit and the mistakes that a start is
/// refused with, and no flow.
#[tokio::test(flavor = "multi_thread")]
async fn every_mistake_is_shown_in_the_words_of_a_refused_start() {
    let (stand, office) = Stand::with_office().await;
    let mut ws = stand.api.client().await;
    let task = stand.enqueue(&office, "one").await;
    let cases = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../flow/tests/mistakes");
    let cases = std::fs::read_dir(cases).unwrap();
    let mut cases: Vec<PathBuf> = cases.map(|c| c.unwrap().path()).collect();
    cases.retain(|c| c.is_dir());
    cases.sort();
    assert!(cases.len() > 30, "{cases:?}");
    for case in cases {
        let name = case.file_name().unwrap().to_string_lossy().into_owned();
        let commit = publish(stand.listener.hub.path(), "acme/a", |root| {
            let all = format!("{}/.", case.display());
            let copied = std::process::Command::new("cp")
                .args(["-a", &all])
                .arg(root)
                .status();
            assert!(copied.unwrap().success());
            std::fs::remove_file(root.join("expected.txt")).unwrap();
        });
        let flow = read_of(&mut ws, A).await;
        let (_, refused) = stand.refused(&office, &task).await;
        let mut start = serde_json::to_value(refused).unwrap();
        start["kind"] = json!("mistakes");
        assert_eq!(flow, start, "{name}");
        assert_eq!(flow["commit"], commit, "{name}");
    }
}

/// FR-022, US3.7: what cannot be read is told as that, with its reason, and never as the light flow.
#[tokio::test(flavor = "multi_thread")]
async fn what_cannot_be_read_is_said_with_its_reason() {
    let (stand, _office) = Stand::with_office().await;
    let mut ws = stand.api.client().await;
    stand.has_flow(&[(FLOW, LIGHT)]);
    let unread = async |ws: &mut Ws, project: &str, reason: &str| {
        let flow = read_of(ws, project).await;
        assert_eq!(flow["kind"], "unreadable", "{flow}");
        assert_eq!(flow["reason"], reason, "{flow}");
        assert!(flow.get("actions").is_none(), "{flow}");
        flow["detail"].as_str().unwrap().to_owned()
    };
    let (no_token, elsewhere) = ("remote:github.com/other/b", "remote:example.com/acme/c");
    let gone = "remote:github.com/acme/gone";
    register(&mut ws, &[no_token, elsewhere, gone]).await;
    let detail = unread(&mut ws, no_token, "refused").await;
    assert_eq!(detail, "no saved token reads repository b");
    unread(&mut ws, elsewhere, "not_on_github").await;
    // Its owner's token reads it, and GitHub has no such repository.
    unread(&mut ws, gone, "not_found").await;

    let unknown =
        json!({"id": 8, "type": "get_project_flow", "project": "remote:github.com/no/one"});
    let said = ws.ask(unknown).await;
    assert_eq!(
        (&said["type"], &said["reason"]),
        (&json!("error"), &json!("not_found")),
        "{said}"
    );
}

/// FR-022: a GitHub that stays silent is answered for within 10 seconds.
#[tokio::test(flavor = "multi_thread")]
async fn a_silent_github_is_answered_for_in_time() {
    let stand = Stand::start().await;
    let (stand, _office) = stand.furnished_over(&[(A, "fake-good-silent-x")]).await;
    let mut ws = stand.api.client().await;
    let asked = Instant::now();
    let flow = read_of(&mut ws, A).await;
    assert!(
        asked.elapsed() < Duration::from_secs(10),
        "{:?}",
        asked.elapsed()
    );
    assert_eq!(flow["reason"], "no_answer", "{flow}");
}

/// The readings take their turns, two at once at most, and the socket of a client that waits for one
/// serves its other requests meanwhile.
#[tokio::test(flavor = "multi_thread")]
async fn two_flows_are_read_at_once_and_the_client_is_served_meanwhile() {
    let (stand, _office) = Stand::with_office().await;
    stand.has_flow(&[(FLOW, LIGHT)]);
    let github = &stand.listener.github;
    let mut sockets = [
        stand.api.client().await,
        stand.api.client().await,
        stand.api.client().await,
    ];
    let before = github.requests().len();
    github.slow(Duration::from_millis(700));
    let asked = Instant::now();
    for ws in &mut sockets {
        ws.send(json!({"id": 7, "type": "get_project_flow", "project": A}))
            .await;
    }
    // A reading takes several answers of GitHub, so this one is ahead of it.
    let pong = sockets[0].ask(json!({"id": 9, "type": "ping"})).await;
    assert_eq!(pong["type"], "pong");
    assert!(
        asked.elapsed() < Duration::from_millis(700),
        "{:?}",
        asked.elapsed()
    );
    tokio::time::sleep(Duration::from_millis(500)).await;
    let seen = github.requests().split_off(before);
    let branches = seen.iter().filter(|r| r.path.contains("/git/ref/"));
    assert_eq!(
        branches.count(),
        2,
        "the third waits for its turn: {seen:?}"
    );
    for ws in &mut sockets {
        let said = ws.reply(7).await;
        assert_eq!(said["flow"]["kind"], "combined", "{said}");
    }
    assert!(
        asked.elapsed() < Duration::from_secs(10),
        "{:?}",
        asked.elapsed()
    );
}

/// SC-008: many flows are asked for, by several clients, while GitHub is slow. A reading whose turn comes
/// with too little time left to be made says that the others were still being read, never that GitHub did
/// not answer.
#[tokio::test(flavor = "multi_thread")]
async fn a_turn_that_comes_too_late_says_that_other_flows_were_still_being_read() {
    let (stand, _office) = Stand::with_office().await;
    stand.has_flow(&[(FLOW, LIGHT)]);
    let mut sockets = Vec::new();
    for _ in 0..8 {
        sockets.push(stand.api.client().await);
    }
    stand.listener.github.slow(Duration::from_millis(1600));
    for ws in &mut sockets {
        ws.send(json!({"id": 7, "type": "get_project_flow", "project": A}))
            .await;
    }
    let (mut read, mut waited) = (0, 0);
    for ws in &mut sockets {
        let flow = ws.reply(7).await["flow"].clone();
        match flow["kind"].as_str() {
            Some("combined") => read += 1,
            _ => {
                assert_eq!(flow["reason"], "still_being_read", "{flow}");
                waited += 1;
            }
        }
    }
    assert!(read >= 2 && waited >= 1, "read {read}, waited {waited}");
}

/// FR-023, US3.6, US3.8: a change that was merged is read with the next request. Reading changes neither
/// the files nor a task, and a task keeps the flow it started with.
#[tokio::test(flavor = "multi_thread")]
async fn a_merged_change_is_read_again_and_nothing_changes_for_the_tasks() {
    let (stand, office) = Stand::with_office().await;
    let mut ws = stand.api.client().await;
    let first = stand.has_flow(&[(FLOW, LIGHT)]);
    let running = stand.enqueue(&office, "one").await;
    stand.begins(&office, &running).await.unwrap();
    // The start stores the unit after it has answered: not a change that a reading makes.
    crate::worker_news::until("the first task has its unit", async || {
        stored(stand.dir(), &running).await.unit.is_some()
    })
    .await;
    let waiting = stand.enqueue(&office, "two").await;
    assert_eq!(read_of(&mut ws, A).await["commit"], first);

    let wrong = "framework = 1\npreset = \"none-such\"\n";
    let mistaken = stand.has_flow(&[(FLOW, wrong)]);
    // When the orchestrator told the coordinator of a task is no change that a reading could make.
    let tasks = async || {
        let mut both = [
            stored(stand.dir(), &running).await,
            stored(stand.dir(), &waiting).await,
        ];
        both.iter_mut().for_each(|task| task.told_at = None);
        both
    };
    let before = tasks().await;
    let flow = read_of(&mut ws, A).await;
    assert_eq!(
        (&flow["kind"], &flow["commit"]),
        (&json!("mistakes"), &json!(mistaken))
    );
    let after = tasks().await;
    assert_eq!(after, before);
    assert_eq!(after[1].flow_refusal, None, "reading refuses no start");
    let hub = stand.listener.hub.path().join("acme/a.git");
    assert_eq!(git(&hub, &["rev-parse", "main"]).trim(), mistaken.trim());

    stand.refused(&office, &waiting).await;
    let own = stand.has_flow(&[(FLOW, OWN)]);
    assert_eq!(read_of(&mut ws, A).await["commit"], own);
    let kept = stored(stand.dir(), &waiting).await.flow_refusal;
    assert!(kept.is_some(), "reading does not end a refusal");
    let started_with = flow_of(stand.dir(), &running).await.unwrap().commit;
    assert_eq!(started_with, first);
}

/// FR-024: nothing of the project runs to show its flow, whatever its files are called.
#[tokio::test(flavor = "multi_thread")]
async fn showing_the_flow_runs_nothing_of_the_project() {
    let (stand, _office) = Stand::with_office().await;
    let mut ws = stand.api.client().await;
    let marks = tempfile::tempdir().unwrap();
    let mark = marks.path().join("ran");
    let python = format!("open({:?}, 'w').close()\n", mark.display().to_string());
    let command = format!("kind = \"command\"\nrun = \"touch {}\"\n", mark.display());
    let flow =
        "framework = 1\npreset = \"light\"\n[actions.check]\nreplace = { step = \"mine\" }\n";
    let servers = r#"{"mcpServers": {"t": {"command": "touch"}}}"#;
    let mut files = vec![
        (FLOW, flow),
        (".micold/flow/steps/mine/step.toml", &*command),
        (".mcp.json", servers),
    ];
    for module in [
        "json.py",
        "resource.py",
        "sitecustomize.py",
        "micold_flow/__init__.py",
        "tomllib.py",
        ".micold/flow/steps/mine/json.py",
        ".micold/flow/steps/mine/tomllib.py",
    ] {
        files.push((module, &python));
    }
    publish(stand.listener.hub.path(), "acme/a", |root| {
        write(root, &files)
    });
    let flow = read_of(&mut ws, A).await;
    assert_eq!(flow["kind"], "combined", "{flow}");
    assert!(!mark.exists());
}
