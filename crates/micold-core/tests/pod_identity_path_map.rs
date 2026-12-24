//! A pod's daemon sees the paths the host names (feature 2492, R4): nothing is mounted at a
//! different path, so the path map is the identity. Pinned before the `MountSet`/`pathmap` call
//! sites are simplified to it. It pins the `None` (no sandbox) arm a pod daemon resolves through:
//! `LinkContext.sandbox` is `Some` only for a container session, which M8 removes.

use std::path::Path;

use micold_core::fleet::sandbox::pathmap::map_for;
use micold_core::sessions::link::resolve::resolve;
use micold_core::sessions::link::{Link, LinkContext, LinkOrigin, Target};

/// What a pod's session resolves links against: no sandbox, so no path translation.
fn pod_context() -> LinkContext {
    LinkContext {
        host_names: vec!["pod-0".to_string()],
        windows_host: false,
        sandbox: None,
    }
}

#[test]
fn a_pod_project_path_maps_to_itself() {
    for path in ["/data/repos/proj", "/data/home/.claude", "/tmp/x y"] {
        assert_eq!(map_for(Path::new(path), false), Path::new(path));
    }
}

#[test]
fn a_file_link_in_a_pod_opens_the_same_path_it_names() {
    for path in ["/data/repos/proj/src/main.rs", "/data/home/notes.md"] {
        let link = Link {
            address: format!("file://{path}"),
            origin: LinkOrigin::Detected,
            cells: Vec::new(),
        };
        let resolved = resolve(link, &pod_context()).expect("a local file link resolves");
        assert_eq!(resolved.target, Target::HostPath(path.to_string()));
        assert!(!resolved.needs_confirmation, "no sandbox, no confirmation");
    }
}
