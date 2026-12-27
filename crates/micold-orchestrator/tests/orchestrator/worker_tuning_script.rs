//! What the start-up script and the variables of a project's workers came to, as a coordinator and
//! a user read it (#2996 T086, T087, FR-021, FR-022): the worker's daemon is a real one that runs
//! the script; the pod test shows how it gets it.

use micold_core::fleet::daemon_instance::WorkerSettingsSpec;
use micold_core::fleet::provisioning::worker_file::WorkerFile;
use micold_core::fleet::worker_report::{NotInEffect, NotInEffectCause};
use micold_core::sessions::session::AiCli;
use micold_daemon::sessions::startup_script::begin;

use super::worker_tuning_changes::settings;
use super::worker_tuning_proposals::text;
use super::worker_tuning_write::object;
use super::*;
use crate::ws_support::Ws;

/// Longer than the pass over the projects takes to come again.
const LOOKED_AT: Duration = Duration::from_secs(1);

fn of_script(value: &str) -> Value {
    text("startup_script", value)
}

fn setting(all: &Value, name: &str) -> Value {
    let mut all = all["settings"].as_array().unwrap().iter();
    let found = all.find(|setting| setting["setting"] == name);
    found.unwrap_or_else(|| panic!("no {name}")).clone()
}

impl Stand {
    /// A worker beside the `known` ones, on a task of its own with its first turn over.
    async fn another(&self, office: &Office, title: &str, known: &[&WorkerRecord]) -> WorkerRecord {
        let task = self.enqueue(office, title).await;
        let start = json!({"task": task});
        self.call(office, "start_task", start).await.unwrap();
        let is_new = |row: &WorkerRecord| row.briefed && known.iter().all(|k| k.unit != row.unit);
        until("it has its brief", async || {
            self.workers().await.iter().any(is_new)
        })
        .await;
        let row = self.workers().await.into_iter().find(is_new).unwrap();
        until("its turn ended", async || !self.in_turn(&row)).await;
        row
    }

    /// The daemon of `row` starts its script again, made with what the project has now, but for the
    /// change of `edit`; what it was made with.
    async fn runs(&self, row: &WorkerRecord, edit: impl FnOnce(&mut WorkerFile)) -> WorkerFile {
        let mut file = WorkerFile::of(self.values().as_ref());
        file.hold_resume = false;
        edit(&mut file);
        let state = self.state_of(row.instance.as_ref().unwrap());
        begin(&state, file.clone(), Duration::from_secs(20));
        let of = file.startup_script.clone();
        until("the script ended", || async {
            of.is_none() || state.worker_start().report().script.is_some()
        })
        .await;
        file
    }

    /// A session of `row` starts in a repository whose own settings have the variables `own`.
    fn session_starts(&self, row: &WorkerRecord, own: Value) {
        let repository = tempfile::tempdir().unwrap();
        let of = repository.path().join(".claude");
        std::fs::create_dir(&of).unwrap();
        std::fs::write(of.join("settings.json"), json!({ "env": own }).to_string()).unwrap();
        let state = self.state_of(row.instance.as_ref().unwrap());
        state
            .worker_start()
            .session_starts_in(repository.path(), AiCli::ClaudeCode);
    }

    /// What the user and the coordinator read of the project's `setting`, which is the same.
    async fn shown(&self, office: &Office, ws: &mut Ws, name: &str) -> Value {
        let list = json!({ "project": A });
        let listed = self.call(office, "list_worker_settings", list).await;
        let of_user = setting(&settings(ws, None).await, name);
        assert_eq!(setting(&listed.unwrap(), name), of_user);
        of_user
    }

    /// Wait until the project's `name` is shown with the member `member` or without it.
    async fn shows(
        &self,
        (office, ws): (&Office, &mut Ws),
        name: &str,
        member: &str,
        there: bool,
    ) -> Value {
        for _ in 0..500 {
            // Two reads can be on both sides of the change.
            let shown = setting(&settings(ws, None).await, name);
            if shown.get(member).is_some() == there {
                return self.shown(office, ws, name).await;
            }
            tokio::time::sleep(LOOK).await;
        }
        panic!("{name} has a {member}: not {there}")
    }

    async fn script_told(&self, office: &Office) -> Vec<Value> {
        let told = self.told(office).await.into_iter();
        told.filter(|(event, _)| event == "worker_script_failed")
            .map(|(_, body)| body)
            .collect()
    }

    /// How often a failure of a script is evidence.
    async fn script_failures(&self) -> u32 {
        let all = self.evidence().await.into_iter();
        all.filter(|record| record.last.kind.as_str() == "script_failed")
            .map(|record| record.count)
            .sum()
    }

    async fn failures_are(&self, count: u32) {
        until("it is evidence", async || {
            self.script_failures().await == count
        })
        .await;
    }
}

/// FR-021: told once for all the workers of the project, also when those that failed are gone, and
/// again once the script changed; a script that was in force before is one more change.
#[tokio::test(flavor = "multi_thread")]
async fn a_failed_script_is_told_once_per_change_of_the_script() {
    let (stand, office) = Stand::proposing().await;
    let mut ws = stand.api.client().await;
    let first = "echo no jq here; exit 3";
    stand.confirmed(&office, &mut ws, of_script(first)).await;
    let (one, task) = stand.briefed(&office).await;
    let two = stand.another(&office, "two", &[&one]).await;
    stand.runs(&one, |_| {}).await;
    stand.failures_are(1).await;
    stand.runs(&two, |_| {}).await;
    stand.failures_are(2).await;
    let told = stand.script_told(&office).await;
    assert_eq!(told.len(), 1, "{told:?}");
    assert_eq!(told[0]["exit_code"], 3);
    assert_eq!(told[0]["unit"], *one.unit);
    assert_eq!(told[0]["task"], *task);
    let words = told[0].to_string();
    assert!(
        words.contains("start-up script failed (exit code 3)"),
        "{words}"
    );
    assert!(words.contains("get_worker_diagnostics"), "{words}");

    let seen = stand.diagnostics(&office, &one.unit).await;
    let script = &seen["startup_script"];
    assert_eq!(
        (&script["result"], &script["exit_code"], &script["tail"]),
        (&json!("failed"), &json!(3), &json!("no jq here"))
    );
    assert!(script["duration_ms"].is_u64(), "{script}");
    assert_eq!(seen.get("last_failure"), None, "the worker works: {seen}");
    assert_eq!(setting(&seen, "startup_script")["value"], first);

    for row in [&one, &two] {
        stand.close(&office, row).await;
    }
    until("both are released", async || {
        stand.workers().await.is_empty()
    })
    .await;
    let three = stand.another(&office, "three", &[]).await;
    stand.runs(&three, |_| {}).await;
    stand.failures_are(3).await;
    assert_eq!(stand.script_told(&office).await.len(), 1, "a third worker");

    stand.confirmed(&office, &mut ws, of_script("exit 4")).await;
    // The pod of before runs the script of before again: that one is over.
    stand
        .runs(&three, |file| file.startup_script = Some("exit 5".into()))
        .await;
    stand.failures_are(4).await;
    assert_eq!(stand.script_told(&office).await.len(), 1, "not in force");
    stand.runs(&three, |_| {}).await;
    stand.failures_are(5).await;
    let told = stand.script_told(&office).await;
    assert_eq!((told.len(), &told[1]["exit_code"]), (2, &json!(4)));

    stand.confirmed(&office, &mut ws, of_script(first)).await;
    stand.runs(&three, |_| {}).await;
    until("it is told again", async || {
        stand.script_told(&office).await.len() == 3
    })
    .await;

    // A revert is a change too: the script of before it failed in its time, and does so again.
    stand.confirmed(&office, &mut ws, of_script("exit 0")).await;
    let view = settings(&mut ws, None).await;
    let revert = json!({"id": 9, "type": "revert_worker_change",
        "change": view["changes"][0]["id"]});
    let reverted = ws.ask(revert).await;
    assert_eq!(reverted["outcome"]["outcome"], "reverted", "{reverted}");
    // Another worker: a process says the same failure of one script once.
    let four = stand.another(&office, "four", &[&three]).await;
    stand.runs(&four, |_| {}).await;
    until("it is told after a revert", async || {
        stand.script_told(&office).await.len() == 4
    })
    .await;
}

/// The changes and proposals of a script hold it whole for a user, who sees a diff, and name it for
/// a coordinator: fifty changes of it would be megabytes in one answer.
#[tokio::test(flavor = "multi_thread")]
async fn a_coordinators_list_of_changes_names_a_script_and_does_not_repeat_it() {
    let (stand, office) = Stand::proposing().await;
    let mut ws = stand.api.client().await;
    stand
        .confirmed(&office, &mut ws, text("env:A", "one"))
        .await;
    for script in ["echo first\nexit 0", "echo second"] {
        stand.confirmed(&office, &mut ws, of_script(script)).await;
    }
    let third = of_script("echo third");
    stand
        .call(&office, "propose_worker_setting", third)
        .await
        .unwrap();
    let list = json!({ "project": A });
    let listed = stand.call(&office, "list_worker_settings", list).await;
    let listed = listed.unwrap();
    let changes = &listed["changes"];
    assert_eq!(changes[0]["old_value"], "a script of 2 lines", "{listed}");
    assert_eq!(changes[0]["new_value"], "a script of 1 line", "{listed}");
    assert_eq!(changes[2]["new_value"], "one", "{listed}");
    let open = &listed["proposals"][0];
    assert_eq!(open["old_value"], "a script of 1 line", "{listed}");
    assert_eq!(open["new_value"], "a script of 1 line", "{listed}");
    assert_eq!(setting(&listed, "startup_script")["value"], "echo second");
    let whole = settings(&mut ws, None).await;
    assert_eq!(whole["changes"][0]["new_value"], "echo second");
    assert_eq!(whole["changes"][1]["new_value"], "echo first\nexit 0");
}

/// US6, FR-023: an addition is confirmed as any setting, the worker's daemon is given it, and the one
/// that the repository has by the name is shown as not in effect. A list names it by its size.
#[tokio::test(flavor = "multi_thread")]
async fn a_confirmed_addition_reaches_the_worker_and_shows_when_it_is_not_in_effect() {
    let (stand, office) = Stand::proposing().await;
    let mut ws = stand.api.client().await;
    let skill = "Run them.\nAll of them.\n";
    for (name, value) in [
        ("instructions", "be short"),
        ("skill:tests", skill),
        ("mcp_server:db", r#"{"command": "db"}"#),
    ] {
        let asked = text(name, value);
        stand.confirmed(&office, &mut ws, asked).await;
    }
    let list = json!({ "project": A });
    let listed = stand.call(&office, "list_worker_settings", list).await;
    let listed = listed.unwrap();
    let changes = &listed["changes"];
    assert_eq!(changes[1]["new_value"], "a text of 2 lines", "{listed}");
    assert_eq!(changes[2]["new_value"], "a text of 1 line", "{listed}");
    assert_eq!(setting(&listed, "skill:tests")["value"], skill);
    let told = stand.told(&office).await.into_iter();
    let told: Vec<Value> = told
        .filter(|(event, _)| event == "worker_proposal_answered")
        .map(|(_, body)| body["value"].clone())
        .collect();
    assert!(told.contains(&json!("a text of 2 lines")), "{told:?}");

    let (row, _) = stand.briefed(&office).await;
    let file = stand.runs(&row, |_| {}).await;
    assert_eq!(file.additions.skills["tests"], skill);
    let state = stand.state_of(row.instance.as_ref().unwrap());
    assert_eq!(state.worker_start().additions(), file.additions);
    let repository = tempfile::tempdir().unwrap();
    let own = NotInEffect {
        setting: "skill:tests".into(),
        because: NotInEffectCause::Repository,
    };
    state
        .worker_start()
        .leaves_out(repository.path(), vec![own]);
    stand.session_starts(&row, json!({}));
    let shown = stand
        .shows((&office, &mut ws), "skill:tests", "mark", true)
        .await;
    assert_eq!(shown["mark"], "not_in_effect", "{shown}");
    let because = shown["because"].as_str().unwrap();
    assert!(because.contains("repository"), "{because}");
    let other = stand.shown(&office, &mut ws, "instructions").await;
    assert_eq!(other.get("mark"), None, "{other}");
}

/// The same for a change that an administrator makes in the cluster, whatever it comes to there.
#[tokio::test(flavor = "multi_thread")]
async fn a_script_that_was_changed_in_the_cluster_is_told_again() {
    let (stand, office) = Stand::proposing().await;
    let has = |script: &str| {
        let spec: WorkerSettingsSpec =
            serde_json::from_value(json!({"project": A, "startupScript": {"value": script}}))
                .unwrap();
        stand.listener.settings.put(&object(), spec);
    };
    has("exit 3");
    let (row, _) = stand.briefed(&office).await;
    stand.runs(&row, |_| {}).await;
    until("it is told", async || {
        stand.script_told(&office).await.len() == 1
    })
    .await;
    // Somebody looks at them, so the passes do.
    let mut ws = stand.api.client().await;
    has("exit 0");
    settings(&mut ws, None).await;
    tokio::time::sleep(LOOKED_AT).await;
    has("exit 3");
    let other = stand.another(&office, "two", &[&row]).await;
    stand.runs(&other, |_| {}).await;
    until("it is told again", async || {
        stand.script_told(&office).await.len() == 2
    })
    .await;
}

/// FR-021, FR-022: how the project's script went and which variable its sessions do not have stays
/// after the last worker is gone, until a newer worker with the values in force says otherwise or
/// the setting changes.
#[tokio::test(flavor = "multi_thread")]
async fn the_newest_report_of_the_values_in_force_is_shown_with_the_projects_settings() {
    let (stand, office) = Stand::proposing().await;
    let mut ws = stand.api.client().await;
    for (name, value) in [
        ("startup_script", "echo hi"),
        ("env:HUB", "a"),
        ("env:B", "b"),
    ] {
        stand.confirmed(&office, &mut ws, text(name, value)).await;
    }
    let (row, _) = stand.briefed(&office).await;
    stand.runs(&row, |_| {}).await;
    stand.session_starts(&row, json!({"HUB": "own"}));
    let hub = stand
        .shows((&office, &mut ws), "env:HUB", "mark", true)
        .await;
    assert_eq!(
        (&hub["value"], &hub["mark"]),
        (&json!("a"), &json!("not_in_effect"))
    );
    let because = hub["because"].as_str().unwrap();
    assert!(
        because.starts_with("set by the repository") && because.ends_with("acme/a"),
        "{hub}"
    );
    let script = stand.shown(&office, &mut ws, "startup_script").await["script"].clone();
    assert_eq!(
        (&script["result"], &script["tail"]),
        (&json!("ok"), &json!("hi"))
    );
    let b = stand.shown(&office, &mut ws, "env:B").await;
    assert_eq!(b.get("mark"), None, "{b}");
    let own = setting(&stand.diagnostics(&office, &row.unit).await, "env:HUB");
    assert_eq!(
        (&own["mark"], &own["because"]),
        (&hub["mark"], &hub["because"])
    );

    stand.close(&office, &row).await;
    until("it is released", async || stand.workers().await.is_empty()).await;
    assert_eq!(
        stand.shown(&office, &mut ws, "env:HUB").await,
        hub,
        "it stays"
    );
    let stand = stand.restart().await;
    let mut ws = stand.api.client().await;
    assert_eq!(
        stand.shown(&office, &mut ws, "env:HUB").await,
        hub,
        "it is stored"
    );

    // A pod with earlier values neither writes nor deletes; what that worker has is its own.
    let next = stand.another(&office, "two", &[]).await;
    let of_before = |file: &mut WorkerFile| file.settings_source = Some("before".into());
    stand
        .runs(&next, |file| {
            of_before(file);
            file.startup_script = Some("exit 9".into());
        })
        .await;
    stand.session_starts(&next, json!({"B": "own"}));
    until("the worker has its own", async || {
        let seen = stand.diagnostics(&office, &next.unit).await;
        seen["startup_script"]["exit_code"] == 9
            && setting(&seen, "env:B")["value"] == "unknown"
            && setting(&seen, "env:B")["waiting_value"] == "b"
    })
    .await;
    assert_eq!(stand.shown(&office, &mut ws, "env:HUB").await, hub);
    let after = stand.shown(&office, &mut ws, "startup_script").await;
    assert_eq!(after["script"], script);
    assert_eq!(
        stand.shown(&office, &mut ws, "env:B").await.get("mark"),
        None
    );

    // One with the values in force does; before its session starts nobody knows of the variables.
    stand.runs(&next, |_| {}).await;
    stand.session_starts(&next, json!({"B": "own"}));
    stand.shows((&office, &mut ws), "env:B", "mark", true).await;
    stand
        .shows((&office, &mut ws), "env:HUB", "mark", false)
        .await;

    // A change of the setting ends what was said of it, and of no other one.
    stand.confirmed(&office, &mut ws, text("env:B", "c")).await;
    let b = stand.shown(&office, &mut ws, "env:B").await;
    assert_eq!((&b["value"], b.get("mark")), (&json!("c"), None));
    let script = stand.shown(&office, &mut ws, "startup_script").await;
    assert_eq!(script["script"]["result"], "ok");
    stand
        .confirmed(&office, &mut ws, of_script("echo ho"))
        .await;
    let script = stand.shown(&office, &mut ws, "startup_script").await;
    assert_eq!(script.get("script"), None, "{script}");
}

/// SC-007: the daemon knows the shape of a credential only; the orchestrator knows this one.
#[tokio::test(flavor = "multi_thread")]
async fn a_known_secret_in_the_output_of_the_script_is_nowhere() {
    const SECRET: &str = "plain-looking-2996-secret";
    let log = crate::mcp::log();
    let (stand, office) = Stand::start().await.furnished_over(&[(A, SECRET)]).await;
    stand
        .templates
        .put(TEMPLATE, super::worker_tuning_proposals::roomy());
    let turn = crate::structured::fixture("text-turn.jsonl");
    let turn = format!("on-message {}\n", turn.display());
    stand.listener.seed("acme/a", &turn);
    let mut ws = stand.api.client().await;
    let script = "echo it says $SAID; exit 1";
    stand.confirmed(&office, &mut ws, of_script(script)).await;
    let (row, _) = stand.briefed(&office).await;
    stand
        .runs(&row, |file| {
            file.env.insert("SAID".into(), SECRET.into());
        })
        .await;
    stand.failures_are(1).await;
    let list = json!({ "project": A });
    let listed = stand.call(&office, "list_worker_settings", list).await;
    let said = json!([
        stand.diagnostics(&office, &row.unit).await,
        listed.unwrap(),
        settings(&mut ws, None).await,
        stand.told(&office).await,
        stand.audited_settings().await,
    ]);
    let said = said.to_string();
    assert!(said.contains("it says ****"), "{said}");
    assert!(!said.contains(SECRET), "{said}");
    let kept = crate::ws_upstreams::walk(stand.dir()).into_iter();
    let kept: Vec<_> = kept
        .filter(|file| {
            let bytes = std::fs::read(file).unwrap_or_default();
            bytes.windows(SECRET.len()).any(|w| w == SECRET.as_bytes())
        })
        .collect();
    assert_eq!(kept.len(), 1, "the file of the tokens alone: {kept:?}");
    let logged = String::from_utf8_lossy(&log.lock().unwrap()).into_owned();
    let ours = |line: &&str| line.contains(" micold_") && line.contains(SECRET);
    assert_eq!(logged.lines().find(ours), None);
}
