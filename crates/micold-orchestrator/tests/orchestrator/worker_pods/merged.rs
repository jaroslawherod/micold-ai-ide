//! A worker whose pull request merged (#2967).

use super::*;

/// The unit is closed after `report_done` with a merged pull request: its place on the host is free,
/// although the squashed commit is on no remote.
#[tokio::test(flavor = "multi_thread")]
async fn closing_a_done_worker_with_a_merged_pr_frees_its_place() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let row = stand.worker(&office, "feat/one").await;
    let at = stand.worktree(&row);
    std::fs::write(at.join("mine"), "").unwrap();
    git(&at, &["add", "mine"]);
    git(&at, &["commit", "-qm", "squashed"]);
    let head = git(&at, &["rev-parse", "HEAD"]);
    stand.github_reads_fail();
    let monitor = format!(
        "INSERT INTO pr_monitors (id, tenant_id, coordinator_id, project, repository, number, state, \
         ci, review, head_sha, version, read_at, failing_checks, created_at) VALUES ('m1', 'default', '{}', '{A}', 'a', 7, \
         'merged', 'none', 'none', '{head}', 1, 1, '[]', 1)",
        office.coordinator
    );
    stand.sql(Box::leak(monitor.into_boxed_str())).await;
    until("its turn ended", async || !stand.in_turn(&row)).await;
    let daemon = row.instance.clone().unwrap();
    let units = stand.units().await;
    let unit = units.iter().find(|u| u.record.id.as_str() == row.unit);
    let session = unit.unwrap().session_id.clone().unwrap();
    let done = json!({"outcome": "succeeded", "prs": [{"number": 7}]});
    stand
        .call_from(&daemon, &session, "report_done", done)
        .await
        .unwrap();
    let closed = stand.close(&office, &row).await;
    assert_eq!(closed["state"], "done", "{closed}");
    stand.nothing_left(&office).await;
    assert!(stand.kept_told(&office).await.is_empty());
}
