//! BUG-2600 (spec 1857 FR-018, `contracts/mcp-parent.md`): `adopt_worktree` gives a worktree whose
//! parent link was lost a parent, only when the user allows it in an application window, and
//! refuses everything else before a prompt is shown.
//!
//! Fixture: `mcp_worktree_parent`'s. S1 is in `default`, S3 in `w`, S5 in `kid`; `w`, `hand` and
//! `kid` were made by hand, so none has a parent.

use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::time::Duration;

use micold_core::platform::mcp::policy::CrossSessionAccess;
use micold_core::platform::protocol::codec::Frame;
use micold_core::platform::protocol::messages::{AdoptParent, ConfirmOperation, DaemonMsg};
use micold_core::sessions::session::SessionId;
use micold_core::workspaces::depth::Depth;
use micold_core::workspaces::worktree::ParentLabel;
use micold_core::workspaces::worktree_parent::ParentChoice;
use micold_daemon::workspaces::ops;
use serde_json::{json, Value};
use tokio::sync::mpsc::UnboundedReceiver;
use tokio::task::JoinHandle;

use crate::mcp_confirmations::prompt_id;
use crate::mcp_confirmations::through_the_tool_server::{
    assert_needs_confirmation, category, confirmation, left_pending, message, next_confirmation,
    no_confirmation_message, within,
};
use crate::mcp_depth_limit::link;
use crate::mcp_role_rules::block;
use crate::mcp_support::*;
use crate::mcp_worktree_parent::{parent_of, restarted, snapshot_parent, Fixture};

type Window = UnboundedReceiver<Frame<DaemonMsg>>;

fn args(worktree: &str, parent: &str) -> Value {
    json!({"worktree": worktree, "parent": parent})
}

/// `caller`'s call, left waiting on a task; returns the call's result.
fn asked_by(f: &Fixture, caller: SessionId, args: Value) -> JoinHandle<Value> {
    let (addr, key) = (f.addr, credential(&f.state, caller));
    tokio::spawn(async move { call_tool(addr, &key, "adopt_worktree", args).await })
}

/// The call of S1, the session in `default`.
fn asked(f: &Fixture, worktree: &str, parent: &str) -> JoinHandle<Value> {
    asked_by(f, sid(1), args(worktree, parent))
}

fn follow_up(f: &Fixture, worktree: &str, parent: &str, id: u64) -> JoinHandle<Value> {
    let mut args = args(worktree, parent);
    args["confirmation_id"] = json!(id);
    asked_by(f, sid(1), args)
}

async fn result_of(call: JoinHandle<Value>) -> Value {
    within("the reply", call).await.unwrap()
}

/// The prompt window `w` is shown is answered with `allow`; the call's result.
async fn answered(f: &Fixture, w: &mut Window, call: JoinHandle<Value>, allow: bool) -> Value {
    let id = prompt_id(&next_confirmation(w).await);
    f.state.answer_confirmation(id, allow);
    let result = result_of(call).await;
    assert_eq!(
        next_confirmation(w).await,
        DaemonMsg::ConfirmationWithdrawn { id }
    );
    result
}

fn assert_ok(result: &Value) {
    assert_eq!(result["isError"], json!(false), "{result}");
}

fn known(name: &str) -> Option<ParentLabel> {
    Some(ParentLabel {
        name: name.into(),
        removed: false,
    })
}

/// The parent of `dir` after a restart and the refresh that follows it.
fn parent_after_a_restart(f: &Fixture, dir: &str) -> (String, String) {
    let reloaded = restarted(f);
    reloaded.refresh_worktrees(f.path());
    let views = reloaded.worktree_parent_views(f.path());
    (
        views[dir].name.clone(),
        views[dir].state.as_str().to_string(),
    )
}

// --- T042: the user's order ---------------------------------------------------------------------

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_allow_gives_a_worktree_without_a_parent_one_that_every_window_and_a_restart_keep() {
    let f = Fixture::new().await;
    let (mut a, mut b) = (fake_window(&f.state), fake_window(&f.state));
    assert_eq!(parent_of(&f.row("hand").await), (None, None));

    let call = asked(&f, "hand", "default");
    let prompt = next_confirmation(&mut a).await;
    let DaemonMsg::ConfirmationRequested {
        id,
        operation,
        target_label,
        caller,
        loss,
        ..
    } = prompt
    else {
        panic!("a prompt: {prompt:?}")
    };
    assert_eq!(
        operation,
        ConfirmOperation::AdoptWorktree {
            dir_name: "hand".into(),
            parent: AdoptParent::ProjectRoot
        }
    );
    assert_eq!((target_label.as_str(), caller), ("hand", sid(1)));
    assert_eq!(loss, None);
    assert_eq!(
        parent_of(&f.row("hand").await),
        (None, None),
        "nothing is recorded before the answer"
    );
    f.state.answer_confirmation(id, true);
    let result = result_of(call).await;
    assert_ok(&result);
    assert_eq!(result["structuredContent"]["ref"], "hand", "{result}");

    assert_eq!(
        parent_of(&f.row("hand").await),
        (Some("default"), Some("known"))
    );
    assert!(
        window_sees(&mut b, Duration::from_secs(5), |catalog| {
            catalog
                .projects
                .iter()
                .flat_map(|p| &p.worktrees)
                .any(|wt| wt.dir_name == "hand" && wt.parent == known("default"))
        })
        .await,
        "a window that did not answer is told too"
    );
    assert_eq!(
        parent_after_a_restart(&f, "hand"),
        ("default".into(), "known".into())
    );
}

/// Any session may rename a worktree, so the prompt carries the directory names, and the project root
/// is said to be it and not named.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_prompt_tells_a_worktree_displayed_as_default_from_the_project_root() {
    let f = Fixture::new().await;
    ops::rename_worktree(&f.state, f.path(), "w", "default").unwrap();
    ops::rename_worktree(&f.state, f.path(), "hand", "kid").unwrap();
    let mut a = fake_window(&f.state);
    let call = asked(&f, "hand", "w");
    let prompt = next_confirmation(&mut a).await;
    let DaemonMsg::ConfirmationRequested {
        id,
        operation,
        target_label,
        ..
    } = prompt
    else {
        panic!("a prompt: {prompt:?}")
    };
    assert_eq!(target_label, "kid");
    assert_eq!(
        operation,
        ConfirmOperation::AdoptWorktree {
            dir_name: "hand".into(),
            parent: AdoptParent::Worktree {
                dir_name: "w".into(),
                display_name: "default".into(),
            },
        }
    );
    f.state.answer_confirmation(id, false);
    result_of(call).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_allow_gives_a_worktree_whose_parent_was_removed_a_new_one() {
    let f = Fixture::new().await;
    f.create(sid(3), "c1", json!({})).await;
    f.delete("w").await;
    assert_eq!(
        parent_of(&f.row("c1").await),
        (Some("w"), Some("removed")),
        "the parent is gone"
    );
    let mut a = fake_window(&f.state);

    let result = answered(&f, &mut a, asked(&f, "c1", "kid"), true).await;

    assert_ok(&result);
    assert_eq!(parent_of(&f.row("c1").await), (Some("kid"), Some("known")));
    assert_eq!(snapshot_parent(&f, "c1"), known("kid"));
    assert_eq!(
        parent_after_a_restart(&f, "c1"),
        ("kid".into(), "known".into())
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_denied_adoption_records_nothing() {
    let f = Fixture::new().await;
    let mut a = fake_window(&f.state);
    let result = answered(&f, &mut a, asked(&f, "hand", "default"), false).await;
    assert_eq!(category(&result), "refused_by_policy", "{result}");
    assert_eq!(confirmation(&result)["outcome"], "declined", "{result}");
    assert_eq!(parent_of(&f.row("hand").await), (None, None));
}

#[tokio::test]
async fn with_no_window_open_the_adoption_needs_confirmation_and_records_nothing() {
    let f = Fixture::new().await;
    let result = result_of(asked(&f, "hand", "default")).await;
    assert_eq!(category(&result), "needs_confirmation", "{result}");
    assert_eq!(parent_of(&f.row("hand").await), (None, None));
}

#[tokio::test(flavor = "current_thread")]
async fn a_late_allow_records_nothing_until_the_follow_up_uses_it_once() {
    let f = Fixture::new().await;
    let mut a = fake_window(&f.state);
    let id = left_pending(&mut a, asked(&f, "hand", "default")).await;
    assert_eq!(parent_of(&f.row("hand").await), (None, None));

    f.state.answer_confirmation(id, true);
    next_confirmation(&mut a).await;
    assert_eq!(
        parent_of(&f.row("hand").await),
        (None, None),
        "an allow alone records nothing"
    );

    assert_ok(&result_of(follow_up(&f, "hand", "default", id)).await);
    assert_eq!(
        parent_of(&f.row("hand").await),
        (Some("default"), Some("known"))
    );
    no_confirmation_message(&mut a).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn no_setting_skips_or_repeats_the_prompt() {
    let every_row = block(&[
        "worker_create_session",
        "worker_create_worktree",
        "worker_delete",
        "worker_stop",
        "worker_interrupt",
        "coordinator_write_repo",
        "agent_parent",
    ]);
    for (access, rules) in [
        (CrossSessionAccess::Auto, ""),
        (CrossSessionAccess::ConfirmEachSend, ""),
        (CrossSessionAccess::Off, ""),
        (CrossSessionAccess::Auto, every_row.as_str()),
    ] {
        let f = Fixture::configured(rules).await;
        f.state.set_cross_session_access(access).unwrap();
        let mut a = fake_window(&f.state);
        let result = answered(&f, &mut a, asked(&f, "hand", "w"), true).await;
        assert_eq!(
            result["isError"],
            json!(false),
            "{access:?} {rules:?}: {result}"
        );
        no_confirmation_message(&mut a).await;
        assert_eq!(parent_of(&f.row("hand").await), (Some("w"), Some("known")));
    }
}

// --- T043: refused before the prompt ------------------------------------------------------------

#[tokio::test]
async fn every_refusal_comes_before_the_prompt_and_records_nothing() {
    let f = Fixture::new().await;
    link(&f.state, f.path(), "w", ParentChoice::Default);
    link(
        &f.state,
        f.path(),
        "kid",
        ParentChoice::Worktree("hand".into()),
    );
    let before = f.state.worktree_parent_views(f.path());
    let mut a = fake_window(&f.state);

    for (caller, worktree, parent, want, says) in [
        (sid(3), "hand", "default", "refused_by_policy", "in default"),
        (sid(1), "default", "w", "invalid_input", "default"),
        (sid(1), "nope", "default", "not_found", "nope"),
        (sid(1), "w", "kid", "conflict", "live parent"),
        (sid(1), "hand", "nope", "invalid_input", "nope"),
        (sid(1), "hand", "hand", "invalid_input", "its own parent"),
        (sid(1), "hand", "kid", "invalid_input", "is below"),
    ] {
        let result = result_of(asked_by(&f, caller, args(worktree, parent))).await;
        assert_eq!(category(&result), want, "{worktree} to {parent}: {result}");
        assert!(
            message(&result).contains(says),
            "{worktree} to {parent}: {result}"
        );
    }

    no_confirmation_message(&mut a).await;
    assert_eq!(f.state.worktree_parent_views(f.path()), before);
}

/// The limit binds the deepest worktree that moves: `hand` itself under a maximum of 1, and only
/// `kid`, below it, under a maximum of 2.
#[tokio::test]
async fn a_worktree_or_a_descendant_that_would_be_too_deep_is_refused_before_the_prompt() {
    for (max, kid_below) in [(1, false), (2, true)] {
        let f = Fixture::configured(&format!("[session]\nmax_depth = {max}\n")).await;
        link(&f.state, f.path(), "w", ParentChoice::Default);
        if kid_below {
            link(
                &f.state,
                f.path(),
                "kid",
                ParentChoice::Worktree("hand".into()),
            );
        }
        let before = f.state.worktree_parent_views(f.path());
        let mut a = fake_window(&f.state);
        let result = result_of(asked(&f, "hand", "w")).await;
        assert_eq!(category(&result), "depth_limit", "max {max}: {result}");
        no_confirmation_message(&mut a).await;
        assert_eq!(f.state.worktree_parent_views(f.path()), before);
    }
}

// --- T043: what changes between the prompt and the allow ----------------------------------------

#[tokio::test(flavor = "current_thread")]
async fn a_worktree_deleted_while_the_prompt_is_open_is_target_gone() {
    // At once, while the call waits.
    let f = Fixture::new().await;
    let mut a = fake_window(&f.state);
    let call = asked(&f, "hand", "default");
    let id = prompt_id(&next_confirmation(&mut a).await);
    f.delete("hand").await;
    let result = result_of(call).await;
    assert_eq!(confirmation(&result)["outcome"], "target_gone", "{result}");
    assert_eq!(
        next_confirmation(&mut a).await,
        DaemonMsg::ConfirmationWithdrawn { id }
    );

    // And while its prompt is retained: the follow-up says so.
    let id = left_pending(&mut a, asked(&f, "kid", "default")).await;
    f.delete("kid").await;
    let result = result_of(follow_up(&f, "kid", "default", id)).await;
    assert_eq!(confirmation(&result)["outcome"], "target_gone", "{result}");
}

/// The allow is for the parent the prompt named, not for its name: gone, or another worktree under
/// the same name, the adoption is a `conflict`.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_parent_deleted_or_recreated_while_the_prompt_is_open_is_a_conflict() {
    for recreated in [false, true] {
        let f = Fixture::new().await;
        let mut a = fake_window(&f.state);
        let call = asked(&f, "hand", "w");
        let id = prompt_id(&next_confirmation(&mut a).await);
        f.delete("w").await;
        if recreated {
            f.create(sid(1), "w", json!({"mode": "existing_local"}))
                .await;
        }
        f.state.answer_confirmation(id, true);
        let result = result_of(call).await;
        assert_eq!(
            category(&result),
            "conflict",
            "recreated {recreated}: {result}"
        );
        assert_eq!(parent_of(&f.row("hand").await), (None, None));
    }
}

#[tokio::test(flavor = "current_thread")]
async fn a_follow_up_whose_parent_was_deleted_or_recreated_is_a_conflict() {
    for recreated in [false, true] {
        let f = Fixture::new().await;
        let mut a = fake_window(&f.state);
        let id = left_pending(&mut a, asked(&f, "hand", "w")).await;
        f.delete("w").await;
        if recreated {
            f.create(sid(1), "w", json!({"mode": "existing_local"}))
                .await;
        }
        f.state.answer_confirmation(id, true);
        let result = result_of(follow_up(&f, "hand", "w", id)).await;
        assert_eq!(
            category(&result),
            "conflict",
            "recreated {recreated}: {result}"
        );
        assert_eq!(parent_of(&f.row("hand").await), (None, None));
    }
}

/// The allow is for one parent: a follow-up that names another is not that call.
#[tokio::test(flavor = "current_thread")]
async fn a_follow_up_with_another_parent_is_not_the_call_the_user_allowed() {
    let f = Fixture::new().await;
    let mut a = fake_window(&f.state);
    let id = left_pending(&mut a, asked(&f, "hand", "default")).await;
    f.state.answer_confirmation(id, true);
    let result = result_of(follow_up(&f, "hand", "w", id)).await;
    assert_eq!(category(&result), "invalid_input", "{result}");
    assert_eq!(parent_of(&f.row("hand").await), (None, None));
    // The call the user allowed still uses the allow, once.
    assert_ok(&result_of(follow_up(&f, "hand", "default", id)).await);
    let again = result_of(follow_up(&f, "hand", "default", id)).await;
    assert_needs_confirmation(&again, "expired", id);
}

// --- A create in flight during an adoption ------------------------------------------------------

/// `git worktree add` runs the repository's `post-checkout` hook, so a hook that waits holds a create
/// between the depth check and the record of the link.
struct HeldCreate {
    started: PathBuf,
    go: PathBuf,
}

impl HeldCreate {
    fn new(f: &Fixture) -> Self {
        let dir = f.path().join(".git");
        let (started, go) = (dir.join("create-started"), dir.join("create-go"));
        let hook = dir.join("hooks/post-checkout");
        std::fs::create_dir_all(hook.parent().unwrap()).unwrap();
        std::fs::write(
            &hook,
            format!(
                "#!/bin/sh\ntouch '{}'\nn=0\nwhile [ ! -e '{}' ] && [ $n -lt 300 ]; do sleep 0.1; \
                 n=$((n+1)); done\n",
                started.display(),
                go.display()
            ),
        )
        .unwrap();
        std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755)).unwrap();
        Self { started, go }
    }

    /// Waits for `create` to be inside the hook. A create that ends first fails the test with its
    /// answer. The wait is long because a loaded CI runner can take seconds to get as far as git.
    async fn wait_until_started(&self, create: &mut tokio::task::JoinHandle<Value>) {
        let started = async {
            while !self.started.exists() {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        };
        tokio::select! {
            result = create => panic!("the create ended before git ran the hook: {result:?}"),
            waited = tokio::time::timeout(Duration::from_secs(25), started) => {
                waited.expect("the create to reach git within 25 s");
            }
        }
    }

    fn release(&self) {
        std::fs::write(&self.go, "").unwrap();
    }
}

/// Puts a stand-in `claude` on the `PATH` of `f`'s sessions, so a create that starts one does not
/// depend on the CLI being installed where the test runs. The returned directory holds it.
///
/// The create looks for the CLI in the new worktree's directory before git makes it, where no
/// startup script can run, so the empty directory is made here; `git worktree add` accepts it.
fn stand_in_claude(f: &Fixture, worktree: &str) -> tempfile::TempDir {
    std::fs::create_dir_all(f.path().join(".claude/worktrees").join(worktree)).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let cli = dir.path().join("claude");
    std::fs::write(&cli, "#!/bin/sh\nexec sleep 600\n").unwrap();
    std::fs::set_permissions(&cli, std::fs::Permissions::from_mode(0o755)).unwrap();
    let script = dir.path().join("env-include.sh");
    std::fs::write(
        &script,
        format!("export PATH=\"{}:$PATH\"\n", dir.path().display()),
    )
    .unwrap();
    f.state
        .set_env_include(Some(true), Some(script.display().to_string()), Some(20))
        .unwrap();
    dir
}

/// S3 creates `c1` under its own worktree `w`, at depth 1 then, so `c1` is admitted at 2. While git
/// works the user gives `w` a parent: `c1` is stored one below where `w` is now, and the call fails
/// `depth_limit` when that is past the maximum, naming the worktree that is left.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_create_whose_parent_is_adopted_meanwhile_stores_the_depth_it_has_and_keeps_the_limit() {
    for (parent, extra, depth, refused) in [
        ("hand", json!({}), 3, false),
        ("kid", json!({}), 4, true),
        ("kid", json!({"ai_cli": "claude_code"}), 4, true),
    ] {
        let f = Fixture::new().await;
        link(
            &f.state,
            f.path(),
            "kid",
            ParentChoice::Worktree("hand".into()),
        );
        let _cli = stand_in_claude(&f, "c1");
        let mut a = fake_window(&f.state);
        let held = HeldCreate::new(&f);
        let mut args = json!({"branch": "c1"});
        args.as_object_mut()
            .unwrap()
            .extend(extra.as_object().cloned().unwrap());
        let (addr, key) = (f.addr, credential(&f.state, sid(3)));
        let mut create =
            tokio::spawn(async move { call_tool(addr, &key, "create_worktree", args).await });
        held.wait_until_started(&mut create).await;

        assert_ok(&answered(&f, &mut a, asked(&f, "w", parent), true).await);
        held.release();
        let result = result_of(create).await;

        if refused {
            assert_eq!(category(&result), "depth_limit", "{parent}: {result}");
            let text = message(&result);
            assert!(text.contains("\"c1\" was created"), "{result}");
            assert!(text.contains("delete_worktree"), "{result}");
        } else {
            assert_ok(&result);
        }
        let standing = f.state.worktree_standings(f.path())["c1"];
        assert_eq!(standing.depth(), Depth(depth), "{parent}");
        assert_eq!(
            parent_of(&f.row("c1").await),
            (Some("w"), Some("known")),
            "{parent}: its creator still finds it"
        );
        assert!(
            !f.state
                .session_standings(f.path())
                .values()
                .any(|s| s.depth() == Depth(4)),
            "no session starts past the maximum"
        );
    }
}
