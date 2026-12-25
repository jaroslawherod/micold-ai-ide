//! BUG-2925: `micold-daemon relay`, the TCP relay that carries the local stack's published API port
//! to the orchestrator's loopback listener.

use std::ffi::OsString;
use std::net::SocketAddr;
use std::time::Duration;

use micold_daemon::fleet::relay::{parse_args, serve};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::time::timeout;

const LIMIT: Duration = Duration::from_secs(5);

async fn relay_to(to: SocketAddr) -> SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(serve(listener, to));
    addr
}

#[tokio::test]
async fn bytes_cross_both_ways_and_a_half_close_reaches_the_other_side() {
    let target = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let relay = relay_to(target.local_addr().unwrap()).await;
    let server = tokio::spawn(async move {
        let (mut conn, _) = target.accept().await.unwrap();
        let mut request = Vec::new();
        // Ends only when the client's shutdown is relayed.
        conn.read_to_end(&mut request).await.unwrap();
        conn.write_all(b"pong:").await.unwrap();
        conn.write_all(&request).await.unwrap();
    });
    let mut client = TcpStream::connect(relay).await.unwrap();
    client.write_all(b"ping").await.unwrap();
    client.shutdown().await.unwrap();
    let mut answer = Vec::new();
    timeout(LIMIT, client.read_to_end(&mut answer))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(answer, b"pong:ping");
    server.await.unwrap();
}

#[tokio::test]
async fn an_unreachable_target_closes_the_client() {
    let gone = {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        listener.local_addr().unwrap()
    };
    let mut client = TcpStream::connect(relay_to(gone).await).await.unwrap();
    let mut buf = [0u8; 1];
    let read = timeout(LIMIT, client.read(&mut buf)).await.unwrap();
    assert!(matches!(read, Ok(0) | Err(_)), "{read:?}");
}

fn args(list: &[&str]) -> Vec<OsString> {
    list.iter().map(OsString::from).collect()
}

#[test]
fn only_a_loopback_target_is_accepted() {
    let ok = parse_args(&args(&["--listen=0.0.0.0:8732", "--to", "127.0.0.1:8730"])).unwrap();
    assert_eq!(ok.listen, "0.0.0.0:8732".parse().unwrap());
    assert_eq!(ok.to, "127.0.0.1:8730".parse().unwrap());
    for bad in [
        &["--listen=0.0.0.0:8732", "--to=10.0.0.1:8730"][..],
        &["--listen=0.0.0.0:8732", "--to=0.0.0.0:8730"],
        &["--listen=0.0.0.0:8732"],
        &["--to=127.0.0.1:8730"],
        &["--listen=nope", "--to=127.0.0.1:8730"],
        &["--listen=0.0.0.0:8732", "--to=127.0.0.1:8730", "--extra"],
    ] {
        assert!(parse_args(&args(bad)).is_err(), "{bad:?}");
    }
}

/// A container's first process has no default signal action: the relay ends the pod's stop only if
/// it handles SIGTERM itself.
#[cfg(unix)]
#[test]
fn the_binary_exits_on_sigterm() {
    use std::io::{BufRead, BufReader};
    use std::process::{Command, Stdio};

    let mut child = Command::new(env!("CARGO_BIN_EXE_micold-daemon-host"))
        .args(["relay", "--listen=127.0.0.1:0", "--to=127.0.0.1:9"])
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut line = String::new();
    BufReader::new(child.stderr.take().unwrap())
        .read_line(&mut line)
        .unwrap();
    assert!(line.contains("relay: listening on 127.0.0.1:"), "{line}");
    assert!(Command::new("kill")
        .args(["-TERM", &child.id().to_string()])
        .status()
        .unwrap()
        .success());
    let status = (0..500)
        .find_map(|_| {
            std::thread::sleep(Duration::from_millis(10));
            child.try_wait().unwrap()
        })
        .unwrap_or_else(|| {
            child.kill().unwrap();
            panic!("the relay did not exit on SIGTERM")
        });
    assert!(status.success(), "{status}");
}
