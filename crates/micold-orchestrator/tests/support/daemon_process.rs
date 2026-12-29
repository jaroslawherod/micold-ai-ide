//! The real `micold-daemon --config` process, for the suites that need it from outside.
#![allow(dead_code)]

use std::ffi::OsStr;
use std::path::Path;
use std::process::{Child, Command, Stdio};

use micold_core::fleet::endpoint::Endpoint;

pub const DAEMON_BIN: &str = env!("CARGO_BIN_EXE_micold-daemon");

/// Kills the daemon even when an assertion fails.
pub struct Daemon(Child);

impl Drop for Daemon {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// Put the daemon's program at `file`, in place of one that is there, as an update does.
pub fn link_program(file: &Path) {
    let _ = std::fs::remove_file(file);
    if std::fs::hard_link(DAEMON_BIN, file).is_err() {
        std::fs::copy(DAEMON_BIN, file).unwrap();
    }
}

/// A host daemon process on `dir` with `body` appended to a minimal `daemon.toml`, and the
/// endpoint it serves clients on.
pub fn start(dir: &Path, body: &str) -> (Daemon, Endpoint) {
    start_with(dir, body, &[])
}

/// [`start`], with `env` in the daemon's environment: its `PATH`, which its sessions get too, or how
/// much it logs.
pub fn start_with(dir: &Path, body: &str, env: &[(&str, &OsStr)]) -> (Daemon, Endpoint) {
    start_program(DAEMON_BIN.as_ref(), dir, body, env)
}

/// [`start_with`], from `program`: a [`link_program`] that the test can replace.
pub fn start_program(
    program: &Path,
    dir: &Path,
    body: &str,
    env: &[(&str, &OsStr)],
) -> (Daemon, Endpoint) {
    let file = dir.join("daemon.toml");
    let text = format!(
        "schema = 1\n[daemon]\nname = \"Process Host\"\nid = \"proc\"\nkind = \"kubernetes\"\n\
         data_dir = '{}'\n{body}",
        dir.join("data").display()
    );
    std::fs::write(&file, text).unwrap();
    std::fs::create_dir_all(dir.join("run")).unwrap();
    let child = Command::new(program)
        .arg("--config")
        .arg(&file)
        .env("HOME", dir)
        .env("XDG_DATA_HOME", dir.join("xdg-data"))
        .env("XDG_RUNTIME_DIR", dir.join("run"))
        .env("MICOLD_LOG", "warn")
        // The log goes to its file, where a test can read it.
        .env_remove("MICOLD_LOG_STDERR")
        .envs(env.iter().copied())
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let run = dir.join("run").join("micold");
    let endpoint = Endpoint {
        socket_path: run.join("daemon.sock"),
        lock_path: run.join("daemon.lock"),
    };
    (Daemon(child), endpoint)
}
