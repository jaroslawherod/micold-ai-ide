//! A task of the Spec Kit preset on the board of the web client, over the real protocol (#3062 US1, T016).

use super::flow_epic::{a_plan_is_written, plan, TWO};
use super::flow_feature::a_feature_is_built;
use super::flow_named::{red, spec_kit, Task};
use super::flow_start::FLOW;
use super::flow_worker::{commits, names, Launched};
use super::*;

/// US1.1, FR-014: a labelled bug from its start to merged, with the flow on its card and in the dialog Steps, and no
/// step of another flow there. `mise run client-e2e-real` runs it and not the gate.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs a browser and the web export: mise run client-e2e-real"]
async fn a_labelled_bug_shows_its_flow_from_start_to_merge_in_the_browser() {
    const ISSUE: u64 = 3111;
    const PULL: u64 = 3211;
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let check = "[actions.check]\nafter = [{ run = \"echo checked\" }]\n";
    let task = Task::with_flow(&stand, &office, ISSUE, &["flow:bug"], check).await;
    let shared = tempfile::tempdir().unwrap();
    let seen = shared.path().join("seen");
    let mut browser = stand.browser("named-flow");
    browser
        .env("MICOLD_REAL_TASK", task.row.task.as_ref().unwrap())
        .env("MICOLD_REAL_SEEN", &seen);
    let mut browser = browser.spawn().expect("npx runs");
    // The window has seen `count` states, one after the other.
    let mut saw = async |count: u64| {
        while std::fs::metadata(&seen).map_or(0, |seen| seen.len()) < count {
            let ended = browser.try_wait().unwrap();
            assert_eq!(ended, None, "it ended before state {count}");
            tokio::time::sleep(LOOK).await;
        }
    };

    saw(1).await;
    task.launched.asks(&["next"]);
    task.chooses(&stand, "bug", "label", &[]);
    task.launched.walks(&["next"]);
    task.hands_in_the_plan(&stand).await;
    let at = stand.worktree(&task.row);
    commits(&at, "blue.txt", "blue\n");
    task.launched.walks(&["at", "implement"]);
    // The task stays here while the window reads its steps: the failed check adds a review round (#3321).
    saw(2).await;
    // US7.1: the check fails, the task comes back and goes by the step `triage-red`, which finds the code at fault.
    let red = json!({"checks": [{"name": "test", "conclusion": "FAILURE"}]});
    stand.reports(&task.row, PULL, red).await;
    stand.returned(&task.row).await;
    task.launched.asks(&["returned", "red"]);
    commits(&at, "blue.txt", "bluer\n");
    let did = task.launched.walks(&["next"]);
    assert!(did.iter().any(|(name, _)| name == "triage-red"), "{did:?}");
    let green = json!({"checks": [{"name": "test", "conclusion": "SUCCESS"}]});
    stand.reports(&task.row, PULL, green).await;
    stand.is_merged(&office, &task.row, PULL).await;
    stand.is_asked(&task.row, 1).await;
    Launched::last_in(&at).walks(&["at", "done"]);
    // The task is Done once its hand-off is reported (#3159).
    let report = json!({"prs_merged": true, "issue": "closed", "body": "each line holds"});
    stand
        .worker_says(&task.row, "report_hand_off", report)
        .await
        .unwrap();
    let ran = browser.wait().await.unwrap();
    assert!(ran.success(), "the browser's part failed: {ran}");
}

/// US2, FR-014: a feature is a design task and two milestone tasks; the dialog Steps of each card names its own
/// flow and has no step of another one.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs a browser and the web export: mise run client-e2e-real"]
async fn a_feature_shows_the_flow_of_each_of_its_tasks_in_the_browser() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let tasks = a_feature_is_built(&stand, &office, 3145, 3261).await;
    let ids: Vec<&str> = tasks
        .iter()
        .map(|task| task.row.task.as_deref().unwrap())
        .collect();
    let mut browser = stand.browser("named-flow");
    browser.env("MICOLD_REAL_FEATURE", ids.join(","));
    let ran = browser.spawn().expect("npx runs").wait().await.unwrap();
    assert!(ran.success(), "the browser's part failed: {ran}");
}

/// US8, FR-014, FR-015: the card of a `plan` task names its flow, its dialog Steps has the steps of an epic alone,
/// and the settings of the project say which steps are for the flow `plan`.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs a browser and the web export: mise run client-e2e-real"]
async fn a_plan_task_shows_its_flow_on_the_card_and_in_the_settings_in_the_browser() {
    const EPIC: u64 = 3166;
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let (task, did) = a_plan_is_written(&stand, &office, EPIC, &plan(EPIC, &TWO)).await;
    let mut listed = task.listed("plan");
    assert_eq!(listed.pop().as_deref(), Some("open-flow-pr"));
    assert_eq!(did, listed);
    let mut browser = stand.browser("named-flow");
    browser
        .env("MICOLD_REAL_PLAN", task.row.task.as_ref().unwrap())
        .env("MICOLD_REAL_PROJECT", A);
    let ran = browser.spawn().expect("npx runs").wait().await.unwrap();
    assert!(ran.success(), "the browser's part failed: {ran}");
}

/// The files of a project with this repository's own flow: the fixture that becomes `.micold/flow/` with the switch.
fn own_flow() -> Vec<(&'static str, String)> {
    let folder =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scripts/tests/fixtures/micold-flow");
    let mut files = spec_kit("");
    files.retain(|(path, _)| *path != FLOW);
    let mut open = vec![folder.clone()];
    while let Some(at) = open.pop() {
        for entry in std::fs::read_dir(at).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                open.push(path);
                continue;
            }
            let name = path.strip_prefix(&folder).unwrap().display();
            let name = Box::leak(format!(".micold/flow/{name}").into_boxed_str());
            files.push((name, std::fs::read_to_string(&path).unwrap()));
        }
    }
    files
}

/// A stand-in program `name` in `folder`.
fn stands_in(folder: &Path, name: &str, script: &str) {
    use std::os::unix::fs::PermissionsExt;
    let at = folder.join(name);
    std::fs::create_dir_all(at.parent().unwrap()).unwrap();
    std::fs::write(&at, format!("#!/usr/bin/env bash\n{script}\n")).unwrap();
    std::fs::set_permissions(&at, std::fs::Permissions::from_mode(0o755)).unwrap();
}

/// A bug of a project with this repository's own flow, ready to implement. Its worktree has the scripts that the
/// steps call, outside of Git: the scoped gate as it is, and a stand-in for the triage. The stand-in `cargo` of the
/// folder that is given back fails while the file `fail` is beside it.
async fn a_task_of_the_own_flow(
    stand: &Stand,
    office: &Office,
    issue: u64,
) -> (Task, tempfile::TempDir) {
    stand.listener.github.label("acme/a", issue, &["flow:bug"]);
    let (row, _) = stand.by_flow(office, &own_flow(), Some(issue)).await;
    let mut task = Task::at_work(stand, row, issue);
    let bin = tempfile::tempdir().unwrap();
    let cargo = "[ -e \"$(dirname \"$0\")/fail\" ] && exit 101; exit 0";
    stands_in(bin.path(), "cargo", cargo);
    stands_in(bin.path(), "gh", "echo 1");
    task.launched.finds_first(bin.path());

    let at = stand.worktree(&task.row);
    let gate = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scripts/autopilot/scoped-gate.sh");
    stands_in(&at, "scripts/autopilot/scoped-gate.sh", "");
    std::fs::copy(gate, at.join("scripts/autopilot/scoped-gate.sh")).unwrap();
    let verdict = "echo '{\"pr\":1,\"overall\": \"CODE\",\"jobs\":[]}'; exit 1";
    stands_in(&at, "scripts/ci/ci-triage.sh", verdict);
    let excluded = at.join(git(&at, &["rev-parse", "--git-path", "info/exclude"]));
    std::fs::create_dir_all(excluded.parent().unwrap()).unwrap();
    std::fs::write(excluded, "scripts/\n").unwrap();

    task.launched.asks(&["next"]);
    task.chooses(stand, "bug", "label", &[]);
    task.launched.walks(&["next"]);
    task.hands_in_the_plan(stand).await;
    (task, bin)
}

/// US4.1 (#3062): a change in the client's sources gets the visual review and one elsewhere does not, and a failing
/// test gives the check again. US4.2: the verdict CODE reaches the fix, and is no failed attempt of the triage.
#[tokio::test(flavor = "multi_thread")]
async fn this_repositorys_own_steps_run_by_what_changed_and_how_its_checks_fail() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let (task, bin) = a_task_of_the_own_flow(&stand, &office, 3181).await;
    let at = stand.worktree(&task.row);
    commits(&at, "apps/client/src/blue.ts", "export const blue = 1;\n");
    std::fs::write(bin.path().join("fail"), "").unwrap();
    task.launched.asks(&["at", "implement"]);
    let check = task.launched.walks_to("scoped-gate");
    let (code, said) = task.launched.calls(&["run", &check]);
    assert_eq!(code, Some(1), "{said}");
    assert_eq!(task.launched.step().0, check, "the check is given again");
    std::fs::remove_file(bin.path().join("fail")).unwrap();
    let did = task.launched.walks(&["next"]);
    assert!(names(&did).contains(&"visual-review"), "{did:?}");

    stand.reports(&task.row, 3381, red()).await;
    let how = task.comes_back_red(&stand, &office).await;
    assert!(how.contains("run on-red/1"), "{how}");
    let did = task.launched.walks(&["next"]);
    assert_eq!(names(&did)[..2], ["ci-triage", "triage-red"], "{did:?}");
    assert!(did[0].1.contains("\"overall\": \"CODE\""), "{did:?}");

    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let (task, _bin) = a_task_of_the_own_flow(&stand, &office, 3182).await;
    commits(&stand.worktree(&task.row), "blue.txt", "blue\n");
    let did = task.launched.walks(&["at", "implement"]);
    let did = names(&did);
    assert!(did.contains(&"scoped-gate"), "{did:?}");
    assert!(!did.contains(&"visual-review"), "{did:?}");
}
