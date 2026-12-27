//! Who a coordinator is and which projects it may start work on. Names no daemon and no path
//! (FR-085).

use micold_core::coordination::coordinator::CoordinatorRecord;
use serde_json::{json, Value};

use super::workers::ProjectFacts;
use crate::coordination::coordinator_calls::selects;

/// The projects of `projects` that `record` selects.
pub fn run(record: &CoordinatorRecord, projects: &[ProjectFacts]) -> Value {
    let selected = projects.iter().filter(|p| {
        let mut entries = record.projects.iter();
        entries.any(|entry| selects(entry, &p.key()))
    });
    let projects: Vec<Value> = selected
        .map(|p| {
            let repositories = p.repositories.iter();
            let repositories: Vec<Value> = repositories
                .map(|(label, url)| json!({ "label": label, "url": url }))
                .collect();
            json!({ "project": p.name, "repositories": repositories })
        })
        .collect();
    json!({
        "role": "coordinator",
        "name": record.name,
        "project": null,
        "projects": projects,
    })
}

#[cfg(test)]
mod tests {
    use micold_core::coordination::coordinator::NewCoordinator;

    use super::*;
    use crate::coordination::operations::fixtures::{shop, Board};
    use micold_core::fleet::store::CoordinatorStore as _;

    #[test]
    fn a_coordinator_sees_the_projects_it_selects_by_name() {
        let board = Board::new();
        let make = |project: &str| {
            let new = NewCoordinator::new(project, vec![project.to_owned()]).unwrap();
            board.coordination.coordinators.create(new, "u").unwrap()
        };
        assert_eq!(run(&make("p"), &[shop()])["projects"][0]["project"], "Shop");
        assert_eq!(run(&make("q"), &[shop()])["projects"], json!([]));
    }
}
