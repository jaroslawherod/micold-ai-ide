//! #1952: the one place a test writes a `#!/bin/sh` stand-in program and makes it executable.
//! Shared by the lib tests of `claude_state.rs` (through `#[path]`) and the integration tests that
//! stand in for `claude`.
#![allow(dead_code)]

use std::os::unix::fs::PermissionsExt;
use std::path::Path;

/// Write `path` as an executable shell script that runs `body`.
pub fn write_sh(path: &Path, body: &str) {
    std::fs::write(path, format!("#!/bin/sh\n{body}")).unwrap();
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
}
