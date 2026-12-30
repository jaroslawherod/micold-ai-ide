//! The fake GitHub of the local stack and the kind e2e (#2126 M3, FR-021; tests only, never in a
//! release image). The server is `micold_e2e::trackers::fake_github`; see its documentation.
//!
//!   micold-fake-github [--listen 0.0.0.0:8080] [--repos /srv/git] [--private-git]
//!                      [--seed owner/repo]... [--seed-private owner/repo]...

use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use micold_e2e::trackers::fake_github::{
    accept_loop, seed_private, seed_repo, seed_review_skipped, Seen,
};

fn main() {
    let mut listen = "0.0.0.0:8080".to_owned();
    let mut repos = PathBuf::from("/srv/git");
    let mut private_git = false;
    let (mut public, mut private) = (Vec::new(), Vec::new());
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--listen" => listen = args.next().expect("--listen needs an address"),
            "--repos" => repos = PathBuf::from(args.next().expect("--repos needs a directory")),
            "--private-git" => private_git = true,
            "--seed" => public.push(args.next().expect("--seed needs owner/repo")),
            "--seed-private" => private.push(args.next().expect("--seed-private needs owner/repo")),
            other => panic!("unknown argument {other}"),
        }
    }
    // The suites report pull requests without a walk through the flow; the one that walks brings its own files.
    seed_review_skipped(&repos, "octo/repo");
    public.iter().for_each(|name| seed_repo(&repos, name));
    private.iter().for_each(|name| seed_private(&repos, name));
    let listener = TcpListener::bind(&listen).unwrap_or_else(|e| panic!("bind {listen}: {e}"));
    eprintln!(
        "fake-github: listening on {listen}, repositories in {}",
        repos.display()
    );
    let log = Arc::new(Mutex::new(Vec::<Seen>::new()));
    accept_loop(&listener, &repos, &log, private_git);
}
