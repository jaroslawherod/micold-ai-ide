//! Spec 2286 M1 T012 (A2; US1 s2, FR-004, FR-006, SC-001): the depth limit on a real stack. A
//! Claude Code session in the project root creates `a`, `b` under `a` and `c` under `b` through the
//! micold tool server, as its MCP client would; `d` under `c` would be depth 4 and is refused with
//! `depth_limit` under the default maximum 3, and its branch is never made. Before any of that
//! (spec 2286 M2, A6), the root session's `neighbourhood` reports the maximum 3 and itself as
//! a worker at depth 0.

use micold_e2e::platform::env::cluster_or_skip;
use serde_json::json;

use crate::mcp_structured::claude_caller;
use crate::relay::in_daemon;
use crate::support::{claude_sessions_lock, Api};

#[test]
fn a_worktree_beyond_the_maximum_depth_is_refused_and_not_created() {
    let Some(cluster) = cluster_or_skip("tokens::mcp_depth") else {
        return;
    };
    let _alone = claude_sessions_lock();
    let api = Api::open(&cluster);
    // Ends the caller's session when the test ends, passed or not.
    let caller = claude_caller(&cluster, &api);
    let tools = &caller.tools;

    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let dir = |level: &str| format!("depth-{level}-{stamp}");
    let near = tools.call("neighbourhood", json!({}));
    assert_eq!(near["max_depth"], 3, "{near}");
    assert_eq!(near["worktree"]["depth"], 0, "{near}");
    assert_eq!(near["worktree"]["role"], "worker", "{near}");

    let a = tools.call("create_worktree", json!({"branch": dir("a")}));
    let mut parent = dir("a");
    for level in ["b", "c"] {
        tools.call(
            "create_worktree",
            json!({"branch": dir(level), "parent": parent}),
        );
        parent = dir(level);
    }

    let refused = tools.result(
        "create_worktree",
        json!({"branch": dir("d"), "parent": parent}),
    );
    assert_eq!(refused["isError"], json!(true), "{refused}");
    let error = &refused["structuredContent"]["error"];
    assert_eq!(error["category"], "depth_limit", "{refused}");
    // Spec 2448: every refusal carries its code and what to do next.
    assert_eq!(error["code"], "depth_limit", "{refused}");
    assert!(
        !error["next"].as_str().unwrap_or_default().is_empty(),
        "{refused}"
    );
    let message = error["message"].as_str().unwrap_or_default();
    for part in ["depth 4", "maximum depth 3", "session.max_depth"] {
        assert!(message.contains(part), "{part}: {message}");
    }

    // The project root is where `a`'s worktree directory sits.
    let a_path = a["path"].as_str().expect("the worktree's path");
    let root = a_path
        .split_once("/.claude/worktrees/")
        .map(|(root, _)| root)
        .expect("a worktree under .claude/worktrees");
    let branches = in_daemon(
        &cluster,
        &format!("git -C '{root}' branch --list '{}'", dir("d")),
    );
    assert!(branches.trim().is_empty(), "branch {} exists", dir("d"));
}
