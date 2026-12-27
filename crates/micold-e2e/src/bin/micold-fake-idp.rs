//! The fake identity provider of the `auth` e2e and the local stack (#1733, FR-024; tests only,
//! never in a release image). The server is `micold_e2e::access::fake_idp`; see its documentation.
//!
//!   micold-fake-idp [--listen 0.0.0.0:8080] [--issuer http://fake-idp:8080]

use std::net::TcpListener;

use micold_e2e::access::fake_idp::FakeIdp;

fn main() {
    let mut listen = "0.0.0.0:8080".to_owned();
    let mut issuer = "http://fake-idp:8080".to_owned();
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--listen" => listen = args.next().expect("--listen needs an address"),
            "--issuer" => issuer = args.next().expect("--issuer needs a URL"),
            other => panic!("unknown argument {other}"),
        }
    }
    let listener = TcpListener::bind(&listen).unwrap_or_else(|e| panic!("bind {listen}: {e}"));
    eprintln!("fake-idp: listening on {listen}, issuer {issuer}");
    FakeIdp::new(&issuer).accept_loop(&listener);
}
