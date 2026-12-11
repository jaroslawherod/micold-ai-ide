//! #1951 US1 (T007, T008): `micold-daemon orchestrator --serve-web` as a real process: it serves the
//! client from its own origin, checks the origin of `/api/ws`, and prints a sign-in link on a
//! terminal and a ready line on a pipe.

use std::io::{BufRead as _, BufReader, Read as _, Write as _};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::Path;
use std::process::{Child, Stdio};
use std::sync::mpsc;
use std::time::Duration;

use crate::restart::orchestrator_process;
use crate::ws_support::{http_post, refused_status, Ws};

const INDEX: &str = "<!doctype html><title>micold</title>local mode client";

/// A loopback address nothing listens on.
fn free_addr() -> SocketAddr {
    TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
}

/// A web directory holding the client's `index.html`.
fn web_dir(dir: &Path) -> std::path::PathBuf {
    let web = dir.join("web");
    std::fs::create_dir_all(&web).unwrap();
    std::fs::write(web.join("index.html"), INDEX).unwrap();
    web
}

fn local_command(dir: &Path, addr: SocketAddr) -> std::process::Command {
    let mut command = orchestrator_process(dir);
    command
        .args(["--serve-web", "--web-dir"])
        .arg(web_dir(dir))
        .arg("--api-addr")
        .arg(addr.to_string());
    command
}

/// The lines a child's stdout produces, as they arrive.
fn lines_of(out: impl std::io::Read + Send + 'static) -> mpsc::Receiver<String> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        for line in BufReader::new(out).lines().map_while(Result::ok) {
            if tx.send(line).is_err() {
                break;
            }
        }
    });
    rx
}

fn next_line(lines: &mpsc::Receiver<String>) -> String {
    lines
        .recv_timeout(Duration::from_secs(60))
        .expect("the orchestrator prints its start-up line")
}

/// A running local-mode orchestrator on a pipe, stopped on drop.
struct Local {
    child: Child,
    addr: SocketAddr,
    first_line: String,
}

impl Local {
    fn start(dir: &Path) -> Self {
        let addr = free_addr();
        let mut child = local_command(dir, addr)
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let lines = lines_of(child.stdout.take().unwrap());
        let first_line = next_line(&lines);
        Self {
            child,
            addr,
            first_line,
        }
    }
}

impl Drop for Local {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// `GET path` (or `method`): the status, the raw head and the body.
fn http(addr: SocketAddr, method: &str, path: &str) -> (u16, String, String) {
    let mut stream = TcpStream::connect(addr).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(10)))
        .unwrap();
    write!(
        stream,
        "{method} {path} HTTP/1.1\r\nHost: h\r\nConnection: close\r\n\r\n"
    )
    .unwrap();
    let mut reply = String::new();
    stream.read_to_string(&mut reply).unwrap();
    let (head, body) = reply.split_once("\r\n\r\n").unwrap_or((&reply, ""));
    let status = head.split(' ').nth(1).and_then(|s| s.parse().ok()).unwrap();
    (status, head.to_owned(), body.to_owned())
}

#[test]
fn the_root_and_a_deep_link_return_the_client() {
    let dir = tempfile::tempdir().unwrap();
    let local = Local::start(dir.path());
    for path in ["/", "/projects/x"] {
        let (status, _, body) = http(local.addr, "GET", path);
        assert_eq!(status, 200, "{path}");
        assert_eq!(body, INDEX, "{path}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn the_own_origin_passes_the_origin_check_and_a_foreign_one_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let local = Local::start(dir.path());
    let own = format!("http://{}", local.addr);
    Ws::connect_unauthenticated(local.addr, "/api/ws", Some(&own))
        .await
        .expect("the own origin is allowed with no --allow-origin");
    let refused =
        Ws::connect_unauthenticated(local.addr, "/api/ws", Some("https://evil.example")).await;
    assert_eq!(refused_status(refused), 403);
}

#[tokio::test(flavor = "multi_thread")]
async fn an_unauthenticated_socket_is_refused_before_any_data() {
    let dir = tempfile::tempdir().unwrap();
    let local = Local::start(dir.path());
    let own = format!("http://{}", local.addr);
    let mut ws = Ws::connect_unauthenticated(local.addr, "/api/ws", Some(&own))
        .await
        .unwrap();
    ws.send(serde_json::json!({"id": 1, "type": "ping"})).await;
    assert!(ws.closed_code().await.is_some());
}

#[test]
fn a_taken_port_fails_the_start_naming_the_address() {
    let dir = tempfile::tempdir().unwrap();
    let taken = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = taken.local_addr().unwrap();
    let output = local_command(dir.path(), addr).output().unwrap();
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains(&addr.to_string()), "{stderr}");
}

#[test]
fn on_a_pipe_the_start_prints_the_ready_line_and_creates_no_link() {
    let dir = tempfile::tempdir().unwrap();
    let local = Local::start(dir.path());
    assert_eq!(
        local.first_line,
        format!(
            "local mode ready on http://{}; run \"micold-daemon orchestrator local link\" for a sign-in link",
            local.addr
        )
    );
    assert!(!local.first_line.contains("link="));
}

/// The orchestrator on a pseudo-terminal: the lines it printed until `done` says stop.
fn on_a_terminal(
    dir: &Path,
    addr: SocketAddr,
) -> (
    Box<dyn portable_pty::Child + Send + Sync>,
    String,
    mpsc::Receiver<String>,
) {
    use portable_pty::{native_pty_system, CommandBuilder, PtySize};
    let pair = native_pty_system()
        .openpty(PtySize {
            rows: 24,
            cols: 200,
            pixel_width: 0,
            pixel_height: 0,
        })
        .unwrap();
    let std = local_command(dir, addr);
    let mut command = CommandBuilder::new(std.get_program());
    command.args(std.get_args());
    for (key, value) in std.get_envs() {
        if let Some(value) = value {
            command.env(key, value);
        }
    }
    let child = pair.slave.spawn_command(command).unwrap();
    drop(pair.slave);
    let lines = lines_of(pair.master.try_clone_reader().unwrap());
    // Keep the master alive for the child's lifetime.
    std::mem::forget(pair.master);
    let first = next_line(&lines);
    (child, first, lines)
}

#[tokio::test(flavor = "multi_thread")]
async fn on_a_terminal_the_start_prints_one_link_that_signs_in_once_and_a_restart_refuses_it() {
    let dir = tempfile::tempdir().unwrap();
    let addr = free_addr();
    let (mut child, line, rest) = on_a_terminal(dir.path(), addr);
    let prefix = format!("http://{addr}/?link=");
    let token = line
        .split_once(&prefix)
        .unwrap_or_else(|| panic!("no link in {line:?}"))
        .1
        .trim()
        .to_owned();
    assert!(!token.is_empty());
    let origin = format!("http://{addr}");
    let body = serde_json::json!({ "token": token }).to_string();
    let (status, _, reply) = http_post(addr, "/auth/local", Some(&origin), &body).await;
    assert_eq!(status, 200, "{reply}");
    assert_ne!(
        http_post(addr, "/auth/local", Some(&origin), &body).await.0,
        200,
        "a link works once"
    );
    // FR-009: after the start line, no line the process prints (stdout or stderr) holds the token.
    while let Ok(later) = rest.recv_timeout(Duration::from_millis(500)) {
        assert!(
            !later.contains(&token),
            "the link token reached a log line: {later}"
        );
    }
    child.kill().unwrap();
    child.wait().unwrap();

    // A second link, then a restart: the link printed before the stop is refused (FR-010).
    let (mut first, line, _) = on_a_terminal(dir.path(), addr);
    let token = line.split_once(&prefix).unwrap().1.trim().to_owned();
    first.kill().unwrap();
    first.wait().unwrap();
    let (mut second, _, _) = on_a_terminal(dir.path(), addr);
    let body = serde_json::json!({ "token": token }).to_string();
    let (status, _, _) = http_post(addr, "/auth/local", Some(&origin), &body).await;
    assert_ne!(status, 200, "a link from before the restart is refused");
    second.kill().unwrap();
    second.wait().unwrap();
}
