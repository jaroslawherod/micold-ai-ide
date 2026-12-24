//! What the search beyond the loaded issues adds to the list (feature 034, FR-005a,
//! contracts/github-issue-source.md §4, data-model §5 invariants 4 and 5).
//!
//! GitHub's search answers with issues the form may already hold, and with issues that matched only
//! in a body or a comment. The first would be listed twice; the second would be shown for a query
//! the user can see nothing of in the row. Both are settled here, before the reducer sees them.

use micold_core::trackers::github::{merge_searched, Issue};

fn issue(number: u64, title: &str) -> Issue {
    Issue::new(number, title.to_string(), Vec::new(), "t".to_string())
}

fn numbers(issues: &[Issue]) -> Vec<u64> {
    issues.iter().map(Issue::number).collect()
}

/// U69 — a searched issue already loaded is not added again (invariant 4); the rest keep GitHub's
/// order.
#[test]
fn merge_drops_loaded_numbers() {
    let loaded = [issue(7, "Loaded"), issue(42, "Also loaded")];
    let searched = vec![
        issue(1200, "Beyond the cap"),
        issue(42, "Also loaded"),
        issue(1100, "Further beyond"),
    ];
    assert_eq!(
        numbers(&merge_searched(&loaded, searched)),
        [1200, 1100],
        "#42 is already loaded; the others are added in GitHub's order"
    );
    assert_eq!(
        merge_searched(&loaded, Vec::new()),
        [],
        "nothing found adds nothing"
    );
}
