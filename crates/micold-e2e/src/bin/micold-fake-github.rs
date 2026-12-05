//! The fake GitHub of the local stack and the kind e2e (#2126 M3, FR-021; tests only, never in a
//! release image). The server is `micold_e2e::fake_github`; see its documentation.
//!
//!   micold-fake-github [--listen 0.0.0.0:8080] [--repos /srv/git] [--private-git]

use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use micold_e2e::fake_github::{accept_loop, seed, Seen};

fn main() {
    let mut listen = "0.0.0.0:8080".to_owned();
    let mut repos = PathBuf::from("/srv/git");
    let mut private_git = false;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--listen" => listen = args.next().expect("--listen needs an address"),
            "--repos" => repos = PathBuf::from(args.next().expect("--repos needs a directory")),
            "--private-git" => private_git = true,
            other => panic!("unknown argument {other}"),
        }
    }
    seed(&repos);
    let listener = TcpListener::bind(&listen).unwrap_or_else(|e| panic!("bind {listen}: {e}"));
    eprintln!(
        "fake-github: listening on {listen}, repositories in {}",
        repos.display()
    );
    let log = Arc::new(Mutex::new(Vec::<Seen>::new()));
    accept_loop(&listener, &repos, &log, private_git);
}
