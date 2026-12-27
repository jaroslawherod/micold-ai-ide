//! #2309 M2: a second orchestrated daemon of one endpoint exits at once. The data lock is held for
//! a process's life, so a twin that waited on it before claiming the endpoint would never exit and
//! two daemons would run (the real-runtime race test counts them).

use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use micold_core::fleet::connect::{connect, Connected};

const DAEMON_BIN: &str = env!("CARGO_BIN_EXE_micold-daemon-host");

struct Daemon(Child);

impl Drop for Daemon {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_second_orchestrated_daemon_exits_instead_of_waiting_on_the_data_lock() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("daemon.toml");
    let socket = dir.path().join("orchestrator.sock");
    std::fs::write(
        &file,
        format!(
            "schema = 1\n[daemon]\nname = \"t\"\nkind = \"kubernetes\"\ndata_dir = '{}'\n\
             [orchestrator_link]\nenabled = true\nsocket = '{}'\n",
            dir.path().join("data").display(),
            socket.display()
        ),
    )
    .unwrap();
    // The only test of this binary, so nothing else reads these; set before a daemon starts.
    std::env::set_var("XDG_RUNTIME_DIR", dir.path().join("run"));
    std::env::set_var("HOME", dir.path());
    let endpoint = micold_core::fleet::endpoint::resolve().expect("resolve the isolated endpoint");
    let start = || {
        Daemon(
            Command::new(DAEMON_BIN)
                .arg("--config")
                .arg(&file)
                .env("HOME", dir.path())
                .env("XDG_DATA_HOME", dir.path().join("data"))
                .env("XDG_RUNTIME_DIR", dir.path().join("run"))
                .env("MICOLD_LOG", "warn")
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .unwrap(),
        )
    };
    let _first = start();
    let began = Instant::now();
    loop {
        if let Ok(Some(Connected::Ready(..))) = connect(&endpoint, "twin-test").await {
            break;
        }
        assert!(
            began.elapsed() < Duration::from_secs(30),
            "the first daemon never accepted a connection"
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    }

    assert!(
        dir.path().join("data/daemon.lock").exists(),
        "the first daemon holds the orchestrated data lock"
    );
    let mut second = start();
    let began = Instant::now();
    let status = loop {
        if let Some(status) = second.0.try_wait().unwrap() {
            break status;
        }
        assert!(
            began.elapsed() < Duration::from_secs(15),
            "the second daemon is still running: it waits on the data lock, not on the endpoint"
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    };
    assert!(status.success(), "the twin exits cleanly, got {status}");
}
