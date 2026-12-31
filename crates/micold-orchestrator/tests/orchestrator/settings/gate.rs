//! The merge gate reads the value of the task's coordinator (#3247, FR-015, US1 1, 2 and 4), also
//! when it changes while a merge is under way.

use std::cell::Cell;
use std::sync::atomic::AtomicI64;
use std::sync::Arc;

use micold_core::coordination::board::DecisionKind;
use micold_orchestrator::coordination::settings_store::{Of, SqlSettingsStore};
use serde_json::json;

use super::{coordinators, settings};
use crate::board::{each, World};
use crate::merge_gate::{Before, Hub};

const C1: Of<'static> = Of::Coordinator("c1");

/// The automatic merge of pull request `number`, whose value came from `source`.
pub(super) fn auto_merged(number: u64, source: &str) -> String {
    format!(
        "micold item.merged repo#{number}@h1 setting: approval before merge is off source={source}"
    )
}

/// One task in REVIEW/SHIP of each of two coordinators in project "a", with pull requests 12 (of
/// "c1") and 13 (of "c2"); the project's own value and that of "c1".
fn two(w: &World, required: bool, of_c1: &str) -> (String, String, SqlSettingsStore) {
    coordinators(w, &["c1", "c2"]);
    w.require(required);
    let store = settings(&w.db);
    store.set(C1, "approval", Some(of_c1)).unwrap();
    let (one, _) = w.in_review();
    let args = json!({"project": "a", "title": "two", "brief": "go", "issue": {"number": 8}});
    let made = w.call("c2", "enqueue_task", args).unwrap();
    let (two, _) = w.reviewed(made["id"].as_str().unwrap().to_owned(), 13);
    (one, two, store)
}

fn pulls() -> Arc<Hub> {
    Hub::with(&[("repo", 12), ("repo", 13)])
}

#[test]
fn only_the_coordinator_set_to_not_required_merges_without_approval() {
    each(|w| {
        let (one, two, _) = two(&w, true, "not_required");
        let hub = pulls();
        assert_eq!(w.gate(&hub), [auto_merged(12, "coordinator")]);
        assert_eq!(w.gate(&hub), [""; 0]);
        assert_eq!(hub.merges(), 1);
        assert_eq!(w.phase(&one), "handoff");
        assert_eq!(w.phase(&two), "review_ship");
    });
}

#[test]
fn a_coordinator_set_to_required_waits_until_the_value_is_removed() {
    each(|w| {
        let (one, two, store) = two(&w, false, "required");
        let hub = pulls();
        assert_eq!(w.gate(&hub), [auto_merged(13, "project:a")]);
        assert_eq!(w.gate(&hub), [""; 0]);
        assert_eq!(w.phase(&two), "handoff");
        assert_eq!(w.phase(&one), "review_ship");
        store.set(C1, "approval", None).unwrap();
        assert_eq!(w.gate(&hub), [auto_merged(12, "project:a")]);
        assert_eq!(w.phase(&one), "handoff");
    });
}

/// Runs the gate with `then` called before the first request of `method` that is no GraphQL one.
/// The PUT is the send.
fn during(w: &World, hub: &Arc<Hub>, method: &str, then: &dyn Fn()) -> Vec<String> {
    let clock = AtomicI64::new(w.now);
    let hook: Before<'_> = &|sent, path| {
        if sent == method && path != "graphql" {
            then();
        }
    };
    w.gate_at(hub, &clock, hook)
}

/// Runs the gate with `then` called once, after the claim of `task` and before its send. No request
/// goes to GitHub there, so the hook is the clock that the send reads for the claim's age.
pub(super) fn after_claim(w: &World, hub: &Arc<Hub>, task: &str, then: &dyn Fn()) -> Vec<String> {
    let ran = Cell::new(false);
    let clock = || {
        if !ran.get() && claimed(w, task) {
            ran.set(true);
            then();
        }
        w.now
    };
    let told = w.gate_by(hub, &clock, &|_, _| ());
    assert!(ran.get(), "the merge was never claimed");
    told
}

fn claimed(w: &World, task: &str) -> bool {
    w.decisions(task).iter().any(|d| d.merging.is_some())
}

#[test]
fn required_set_between_claim_and_send_ends_an_automatic_decision() {
    each(|w| {
        coordinators(&w, &["c1"]);
        w.require(false);
        let store = settings(&w.db);
        let (task, _) = w.in_review();
        let hub = Hub::with(&[("repo", 12)]);
        let told = after_claim(&w, &hub, &task, &|| {
            store.set(C1, "approval", Some("required")).unwrap();
        });
        assert_eq!(told, [""; 0]);
        assert_eq!(hub.merges(), 0);
        assert_eq!(w.gate(&hub), [""; 0]);
        assert_eq!(hub.merges(), 0);
        assert_eq!(w.phase(&task), "review_ship");
        let held = w.decisions(&task);
        assert!(!held.is_empty());
        assert!(
            held.iter().all(|d| !d.decision.open && d.merging.is_none()),
            "{held:?}"
        );
    });
}

#[test]
fn required_set_between_claim_and_send_lets_the_owners_approval_go_out() {
    each(|w| {
        coordinators(&w, &["c1"]);
        w.require(false);
        let store = settings(&w.db);
        let (task, _) = w.in_review();
        w.asks(&task, DecisionKind::Approve, "h1").unwrap();
        let hub = Hub::with(&[("repo", 12)]);
        let told = after_claim(&w, &hub, &task, &|| {
            store.set(C1, "approval", Some("required")).unwrap();
        });
        assert_eq!(told, ["ann item.merged repo#12@h1 approved"]);
        assert_eq!(hub.merges(), 1);
        assert_eq!(w.phase(&task), "handoff");
    });
}

#[test]
fn a_change_after_the_send_leaves_the_claimed_source_in_the_audit() {
    each(|w| {
        coordinators(&w, &["c1"]);
        w.require(true);
        let store = settings(&w.db);
        store.set(C1, "approval", Some("not_required")).unwrap();
        let (task, _) = w.in_review();
        let hub = Hub::with(&[("repo", 12)]);
        let told = during(&w, &hub, "PUT", &|| {
            store.set(C1, "approval", Some("required")).unwrap();
        });
        assert_eq!(told, [auto_merged(12, "coordinator")]);
        assert_eq!(w.phase(&task), "handoff");
    });
}
