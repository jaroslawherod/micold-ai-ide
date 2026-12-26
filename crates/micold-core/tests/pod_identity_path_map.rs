//! A pod's daemon sees the paths a link names (feature 2492, R4): nothing is mounted at another
//! path, so a file link opens the path it carries.

use micold_core::sessions::link::resolve::resolve;
use micold_core::sessions::link::{Link, LinkContext, LinkOrigin, Target};

/// What a pod's session resolves links against: no sandbox, so no path translation.
fn pod_context() -> LinkContext {
    LinkContext {
        host_names: vec!["pod-0".to_string()],
        windows_host: false,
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
    }
}
