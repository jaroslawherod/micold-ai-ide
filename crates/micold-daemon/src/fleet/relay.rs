//! `micold-daemon relay --listen <addr> --to <loopback addr>` (BUG-2925): a TCP relay. In the local
//! stack's orchestrator pod it carries the published API port to the API, which stays on the pod's
//! loopback. It reads nothing of what it carries; the API's own token check applies to every request.

use std::ffi::OsString;
use std::net::SocketAddr;
use std::time::Duration;

use tokio::net::{TcpListener, TcpStream};

/// The two addresses of `relay`.
#[derive(Debug)]
pub struct Args {
    pub listen: SocketAddr,
    pub to: SocketAddr,
}

/// `--listen <addr>` and `--to <addr>`, each also as `--flag=<addr>`. `--to` must be loopback: the
/// relay makes a loopback listener reachable, and is no way to reach another host.
pub fn parse_args(args: &[OsString]) -> Result<Args, String> {
    let (mut listen, mut to) = (None, None);
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        let arg = arg.to_str().ok_or("an argument is not UTF-8")?;
        let (flag, inline) = match arg.split_once('=') {
            Some((flag, value)) => (flag, Some(value)),
            None => (arg, None),
        };
        let slot = match flag {
            "--listen" => &mut listen,
            "--to" => &mut to,
            _ => return Err(format!("unknown argument {arg}")),
        };
        let value = match inline {
            Some(value) => value,
            None => args
                .next()
                .and_then(|v| v.to_str())
                .ok_or_else(|| format!("{flag} needs an address"))?,
        };
        *slot = Some(
            value
                .parse::<SocketAddr>()
                .map_err(|e| format!("{flag} {value}: {e}"))?,
        );
    }
    let listen = listen.ok_or("--listen is required")?;
    let to = to.ok_or("--to is required")?;
    if !to.ip().is_loopback() {
        return Err(format!("--to {to} is not a loopback address"));
    }
    Ok(Args { listen, to })
}

/// Relays every connection of `listener` to `to`, until the future is dropped.
pub async fn serve(listener: TcpListener, to: SocketAddr) {
    loop {
        match listener.accept().await {
            Ok((client, _)) => {
                tokio::spawn(carry(client, to));
            }
            Err(e) => {
                eprintln!("micold-daemon: relay: accept: {e}");
                // Out of descriptors, for example: do not spin.
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
        }
    }
}

/// One connection, both directions, a half-close passed on. An unreachable target drops the client.
async fn carry(mut client: TcpStream, to: SocketAddr) {
    match TcpStream::connect(to).await {
        // A reset by either side is how a connection ends, not something to report.
        Ok(mut target) => {
            let _ = tokio::io::copy_bidirectional(&mut client, &mut target).await;
        }
        Err(e) => eprintln!("micold-daemon: relay: connect {to}: {e}"),
    }
}

/// Serves until SIGTERM or Ctrl+C. A container's first process has no default signal action, so
/// without a handler the pod's stop would wait out its whole grace period.
async fn run(args: Args) -> std::io::Result<()> {
    let listener = TcpListener::bind(args.listen).await?;
    // Registered before the line below: a signal sent after it is handled.
    #[cfg(unix)]
    let mut term = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())?;
    #[cfg(unix)]
    let terminated = term.recv();
    #[cfg(not(unix))]
    let terminated = std::future::pending::<Option<()>>();
    eprintln!(
        "micold-daemon: relay: listening on {}, to {}",
        listener.local_addr()?,
        args.to
    );
    tokio::select! {
        _ = terminated => Ok(()),
        result = tokio::signal::ctrl_c() => result,
        () = serve(listener, args.to) => Ok(()),
    }
}

/// The subcommand; returns the exit status.
pub fn main(args: &[OsString]) -> i32 {
    let result = parse_args(args).and_then(|args| {
        tokio::runtime::Runtime::new()
            .and_then(|runtime| runtime.block_on(run(args)))
            .map_err(|e| e.to_string())
    });
    match result {
        Ok(()) => 0,
        Err(message) => {
            eprintln!("micold-daemon: relay: {message}");
            1
        }
    }
}
