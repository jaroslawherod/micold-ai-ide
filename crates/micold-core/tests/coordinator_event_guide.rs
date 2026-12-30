//! The guide's table of what wakes a coordinator (#3230 FR-020, SC-008): `docs/user-guide/agent-tools.md`
//! names every event of a coordinator's inbox with its class, and no other.

use std::collections::{BTreeMap, BTreeSet};

use micold_core::coordination::wake::{CoordinatorEvent, WakeClass};

use crate::support::marked_table::{cells, marked_section};

/// What the guide says of `class`.
fn words(class: WakeClass) -> &'static str {
    match class {
        WakeClass::Now => "at once",
        WakeClass::Grouped => "within about a minute",
        WakeClass::Quiet => "not by itself",
    }
}

/// What the guide has to say of `event`: one entry for each class that it can have.
fn expected(event: CoordinatorEvent) -> BTreeSet<String> {
    let bodies = [
        r#"{"resumed": true, "task": "t"}"#,
        r#"{"resumed": false, "task": null}"#,
    ];
    let classes = bodies.iter().map(|body| event.class(body));
    classes.map(|class| words(class).to_owned()).collect()
}

#[test]
fn coordinator_event_guide_lists_every_event_with_its_class() {
    let section = marked_section("docs/user-guide/agent-tools.md", "coordinator-events");
    let mut listed: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut others = 0;
    for row in cells(&section) {
        let [message, wakes, when] = &row[..] else {
            panic!("three cells: {row:?}");
        };
        assert!(!when.is_empty(), "{row:?}");
        let Some((name, _)) = message.strip_prefix('`').and_then(|m| m.split_once('`')) else {
            // Questions, dones and notices are no events.
            assert_eq!(wakes, words(WakeClass::Now), "{row:?}");
            others += 1;
            continue;
        };
        let classes = listed.entry(name.to_owned()).or_default();
        assert!(classes.insert(wakes.clone()), "twice in the guide: {row:?}");
    }
    assert_eq!(others, 3, "a question, a done and a notice");
    let all = CoordinatorEvent::ALL.iter();
    let all: BTreeMap<String, BTreeSet<String>> = all
        .map(|event| (event.as_str().to_owned(), expected(*event)))
        .collect();
    assert_eq!(listed, all, "the guide, then the runtime");
}
