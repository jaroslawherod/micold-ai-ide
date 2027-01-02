//! The finished items a client's feed leaves out (#3549): of the workers, ended tasks and merged or
//! closed pull requests, a snapshot carries the recent ones and every one that active work names. The
//! rest is counted, and a client reads it with `list_children`, `list_queue` and `list_prs`.

use std::collections::{BTreeMap, BTreeSet};

use crate::coordination::pr_monitor::PrState;

use crate::platform::client_api::messages::{
    ChildRow, ChildState, PrRow, Snapshot, TaskPhase, TaskRow, WorkerPodState,
};

/// The finished items kept of each kind: workers and pull requests per coordinator, ended tasks per
/// project.
pub const RECENT: usize = 20;

/// As the client's `isFinished`: done, and nothing about its pod to act on.
fn finished(child: &ChildRow) -> bool {
    let offered = child.pod.as_ref().is_some_and(|pod| {
        pod.without_pod.is_some()
            || matches!(
                pod.state,
                WorkerPodState::Kept | WorkerPodState::Unreachable
            )
    });
    child.state == ChildState::Done && !offered
}

fn ended(task: &TaskRow) -> bool {
    matches!(
        task.phase,
        TaskPhase::Done | TaskPhase::Failed | TaskPhase::Cancelled | TaskPhase::Rejected
    )
}

/// The indices of the [`RECENT`] greatest by `at` of each group, among the rows that `group` names.
/// Ties go to the later row.
fn recent<T>(
    rows: &[T],
    group: impl Fn(&T) -> Option<&str>,
    at: impl Fn(&T) -> i128,
) -> BTreeSet<usize> {
    let mut groups: BTreeMap<&str, Vec<(i128, usize)>> = BTreeMap::new();
    for (index, row) in rows.iter().enumerate() {
        if let Some(group) = group(row) {
            groups.entry(group).or_default().push((at(row), index));
        }
    }
    let mut out = BTreeSet::new();
    for mut members in groups.into_values() {
        members.sort_unstable_by(|a, b| b.cmp(a));
        out.extend(members.iter().take(RECENT).map(|(_, index)| *index));
    }
    out
}

/// Leaves out of `snapshot` the finished items beyond the recent ones, and counts them on their
/// coordinator and project board. A row whose coordinator or board the snapshot lacks stays, as
/// nothing would say that it is left out.
pub fn trim_history(snapshot: &mut Snapshot) {
    let coordinators: BTreeSet<&str> = snapshot
        .coordinators
        .iter()
        .map(|c| c.id.as_str())
        .collect();
    let boards: BTreeSet<&str> = snapshot
        .project_boards
        .iter()
        .map(|b| b.project.as_str())
        .collect();

    // The units that active work names: they stay whole, whatever their age.
    let mut active: BTreeSet<&str> = BTreeSet::new();
    active.extend(
        snapshot
            .children
            .iter()
            .filter(|c| !finished(c))
            .map(|c| c.unit.as_str()),
    );
    let after: BTreeSet<&str> = snapshot
        .tasks
        .iter()
        .filter(|t| !ended(t))
        .filter_map(|t| t.after.as_deref())
        .collect();
    active.extend(
        snapshot
            .tasks
            .iter()
            .filter(|t| !ended(t) || after.contains(t.id.as_str()))
            .filter_map(|t| t.unit.as_deref()),
    );
    let open = |p: &&PrRow| p.state == PrState::Open;
    active.extend(
        snapshot
            .prs
            .iter()
            .filter(open)
            .flat_map(|p| p.units.iter().map(String::as_str)),
    );

    let recent_children = recent(
        &snapshot.children,
        |c| {
            (finished(c) && coordinators.contains(c.coordinator.as_str())).then_some(&c.coordinator)
        },
        |c| c.last_activity.into(),
    );
    let recent_tasks = recent(
        &snapshot.tasks,
        // `list_queue` of a removed coordinator is not asked, so its tasks stay.
        |t| {
            (ended(t)
                && boards.contains(t.project.as_str())
                && coordinators.contains(t.coordinator.as_str()))
            .then_some(&t.project)
        },
        |t| t.phase_since.into(),
    );
    // A monitor has no time: its number is the order within a repository, and near enough across.
    let recent_prs = recent(
        &snapshot.prs,
        |p| {
            (p.state != PrState::Open && coordinators.contains(p.coordinator.as_str()))
                .then_some(&p.coordinator)
        },
        |p| p.number.into(),
    );

    // Whole units: what one kept row names, the others keep too.
    let mut kept = active.clone();
    kept.extend(
        recent_children
            .iter()
            .map(|&i| snapshot.children[i].unit.as_str()),
    );
    kept.extend(
        recent_tasks
            .iter()
            .filter_map(|&i| snapshot.tasks[i].unit.as_deref()),
    );

    let keep_child: Vec<bool> = snapshot
        .children
        .iter()
        .map(|c| {
            !finished(c)
                || !coordinators.contains(c.coordinator.as_str())
                || kept.contains(c.unit.as_str())
        })
        .collect();
    let keep_task: Vec<bool> = snapshot
        .tasks
        .iter()
        .enumerate()
        .map(|(i, t)| {
            !ended(t)
                || !boards.contains(t.project.as_str())
                || !coordinators.contains(t.coordinator.as_str())
                || recent_tasks.contains(&i)
                || after.contains(t.id.as_str())
                || t.unit.as_deref().is_some_and(|u| kept.contains(u))
        })
        .collect();
    let named: BTreeSet<(&str, &str, u64)> = snapshot
        .children
        .iter()
        .zip(&keep_child)
        .filter(|(_, keep)| **keep)
        .flat_map(|(c, _)| {
            c.prs
                .iter()
                .map(|p| (c.project.as_str(), p.repository.as_str(), p.number))
        })
        .collect();
    let keep_pr: Vec<bool> = snapshot
        .prs
        .iter()
        .enumerate()
        .map(|(i, p)| {
            p.state == PrState::Open
                || !coordinators.contains(p.coordinator.as_str())
                || recent_prs.contains(&i)
                || named.contains(&(p.project.as_str(), p.repository.as_str(), p.number))
                || p.units.iter().any(|u| active.contains(u.as_str()))
        })
        .collect();

    let mut workers: BTreeMap<String, u32> = BTreeMap::new();
    for (c, keep) in snapshot.children.iter().zip(&keep_child) {
        if !keep {
            *workers.entry(c.coordinator.clone()).or_default() += 1;
        }
    }
    let mut prs: BTreeMap<String, u32> = BTreeMap::new();
    for (p, keep) in snapshot.prs.iter().zip(&keep_pr) {
        if !keep {
            *prs.entry(p.coordinator.clone()).or_default() += 1;
        }
    }
    let mut done: BTreeMap<String, u32> = BTreeMap::new();
    for (t, keep) in snapshot.tasks.iter().zip(&keep_task) {
        if !keep {
            *done.entry(t.project.clone()).or_default() += 1;
        }
    }

    let mut flags = keep_child.into_iter();
    snapshot.children.retain(|_| flags.next().unwrap_or(true));
    let mut flags = keep_task.into_iter();
    snapshot.tasks.retain(|_| flags.next().unwrap_or(true));
    let mut flags = keep_pr.into_iter();
    snapshot.prs.retain(|_| flags.next().unwrap_or(true));
    for c in &mut snapshot.coordinators {
        c.older_workers = workers.get(&c.id).copied().unwrap_or(0);
        c.older_prs = prs.get(&c.id).copied().unwrap_or(0);
    }
    for b in &mut snapshot.project_boards {
        b.older_done = done.get(&b.project).copied().unwrap_or(0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};

    fn child(unit: u32) -> Value {
        json!({"unit": format!("u{unit}"), "coordinator": "c", "project": "p", "state": "done",
            "workspace": [], "prs": [{"repository": "app", "number": unit}],
            "ready_to_close": true, "last_activity": unit})
    }

    fn task(unit: u32, phase: &str) -> Value {
        json!({"id": format!("t{unit}"), "unit": format!("u{unit}"), "coordinator": "c",
            "title": "x", "project": "p", "phase": phase, "phase_since": unit,
            "position": unit, "holds_slot": false})
    }

    fn pr(unit: u32, state: &str) -> Value {
        json!({"key": format!("p/app#{unit}"), "coordinator": "c", "project": "p",
            "repository": "app", "number": unit, "state": state, "ci": "passing",
            "review": "none", "units": [format!("u{unit}")]})
    }

    fn history(children: Vec<Value>, tasks: Vec<Value>, prs: Vec<Value>) -> Snapshot {
        let coordinators = vec![serde_json::from_value(json!({"id": "c", "name": "c",
            "projects": ["p"], "runtime": {"state": "running", "attempts": 0}}))
        .unwrap()];
        let project_boards = vec![serde_json::from_value(json!({"project": "p",
            "limits": {"plan": 1, "implement": 1, "ci": 1, "review_ship": 1},
            "rules": {"max_ci_bounces": 1, "return_overflow": 1, "review_reminder_hours": 1,
                "fast_path_label": "", "no_checks_green": false, "auto_start": false,
                "max_waiting_in_plan": 1}, "own": {},
            "global_cap": 1, "require_approval": true, "require_approval_set": false,
            "overridden_by": {}}))
        .unwrap()];
        Snapshot {
            coordinators,
            project_boards,
            children: from(children),
            tasks: from(tasks),
            prs: from(prs),
            ..Snapshot::default()
        }
    }

    fn from<T: serde::de::DeserializeOwned>(rows: Vec<Value>) -> Vec<T> {
        rows.into_iter()
            .map(|r| serde_json::from_value(r).unwrap())
            .collect()
    }

    #[test]
    fn finished_items_are_not_all_carried() {
        let mut s = history(
            (1..=100).map(child).collect(),
            (1..=100).map(|u| task(u, "done")).collect(),
            (1..=100).map(|u| pr(u, "merged")).collect(),
        );
        trim_history(&mut s);
        assert_eq!((s.children.len(), s.tasks.len(), s.prs.len()), (20, 20, 20));
        assert_eq!(s.children[0].unit, "u81", "the recent ones stay");
        assert_eq!(s.coordinators[0].older_workers, 80);
        assert_eq!(s.coordinators[0].older_prs, 80);
        assert_eq!(s.project_boards[0].older_done, 80);
    }

    #[test]
    fn what_active_work_names_stays_whatever_its_age() {
        let mut tasks: Vec<Value> = (1..=50).map(|u| task(u, "done")).collect();
        let mut live = task(100, "implement");
        live["after"] = json!("t1");
        tasks.push(live);
        let mut working = child(2);
        working["state"] = json!("working");
        let mut children: Vec<Value> = (3..=50).map(child).collect();
        children.push(working);
        let mut prs: Vec<Value> = (4..=50).map(|u| pr(u, "merged")).collect();
        prs.push(pr(3, "open"));
        let mut s = history(children, tasks, prs);
        trim_history(&mut s);
        let has = |unit: &str| s.tasks.iter().any(|t| t.unit.as_deref() == Some(unit));
        assert!(has("u1"), "a task that another comes after");
        assert!(has("u2"), "the task of a working child");
        assert!(has("u3"), "the task of an open pull request");
        assert!(s.children.iter().any(|c| c.unit == "u3"));
        assert!(s.prs.iter().any(|p| p.number == 3));
    }

    #[test]
    fn a_short_history_is_whole_and_counts_nothing() {
        let mut s = history(vec![child(1)], vec![task(1, "done")], vec![pr(1, "merged")]);
        let whole = s.clone();
        trim_history(&mut s);
        assert_eq!(s, whole);
    }
}
