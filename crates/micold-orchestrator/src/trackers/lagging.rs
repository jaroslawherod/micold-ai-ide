//! Which daemons cannot follow a project's issue tracker (#2341): the registry's answer names them
//! beside each project that has one.

use micold_core::platform::client_api::messages::RegistryProject;

/// Whether a daemon can follow the registry's tracker.
pub(crate) trait TrackerSupport {
    /// Whether `daemon` announced `issue-tracker/1`; `None` for one that never linked.
    fn follows_issue_tracker(&self, daemon: &str) -> Option<bool>;
}

/// Fill in `tracker_lagging` of each project with a tracker: the daemons placing it that linked
/// and cannot follow it.
pub(crate) fn mark(host: &impl TrackerSupport, projects: &mut [RegistryProject]) {
    for project in projects.iter_mut().filter(|p| p.tracker.is_some()) {
        project.tracker_lagging = project
            .placements
            .iter()
            .filter(|p| host.follows_issue_tracker(&p.daemon) == Some(false))
            .map(|p| p.daemon.clone())
            .collect();
        project.tracker_lagging.dedup();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use micold_core::workspaces::project_registry::ProjectTracker;

    /// `old` linked and cannot follow, `new` can, any other never linked.
    struct Daemons;

    impl TrackerSupport for Daemons {
        fn follows_issue_tracker(&self, daemon: &str) -> Option<bool> {
            match daemon {
                "old" => Some(false),
                "new" => Some(true),
                _ => None,
            }
        }
    }

    fn project(tracker: Option<ProjectTracker>) -> RegistryProject {
        let placement =
            |daemon: &str, path: &str| serde_json::json!({"daemon": daemon, "path": path});
        serde_json::from_value(serde_json::json!({
            "identity": "remote:github.com/o/shop", "name": "shop", "token_choice": "none",
            "tracker": tracker,
            "placements": [placement("new", "/a"), placement("old", "/a"), placement("old", "/b"),
                placement("unseen", "/a")],
        }))
        .unwrap()
    }

    #[test]
    fn a_daemon_that_linked_and_cannot_follow_is_named_once_and_only_beside_a_tracker() {
        let tracker = serde_json::from_value(serde_json::json!({
            "kind": "none", "github": {}, "origin": "user",
        }))
        .unwrap();
        let mut projects = [project(Some(tracker)), project(None)];
        mark(&Daemons, &mut projects);
        assert_eq!(projects[0].tracker_lagging, ["old"]);
        assert!(projects[1].tracker_lagging.is_empty());
    }
}
