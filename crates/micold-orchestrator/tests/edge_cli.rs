//! `micold-daemon edge` (#2051): argument parsing, enrollment against a real endpoint on loopback,
//! the link staying up, and the exit statuses of the subcommand.

// unix-only: the enrollment rig and the key file modes it checks rely on Unix paths and permissions.
#![cfg(unix)]

use std::ffi::OsString;
use std::path::Path;
use std::time::Duration;

use micold_core::access::enroll::CreateToken;
use micold_core::platform::protocol::routing::WireDaemonId;
use micold_daemon::fleet::edge::{ensure_enrolled, main_with, run, EdgeArgs};

#[path = "support/enroll_rig.rs"]
mod enroll_rig;
use enroll_rig::{rig, Rig};

fn env_of(rig_port: u16, ca: &str, name: &str) -> impl Fn(&str) -> Option<String> {
    let (ca, name) = (ca.to_owned(), name.to_owned());
    move |key| {
        Some(match key {
            "MICOLD_EDGE_NAME" => name.clone(),
            "MICOLD_EDGE_LINK_URL" => "https://127.0.0.1:1".to_owned(),
            "MICOLD_EDGE_ENROLL_URL" => format!("https://127.0.0.1:{rig_port}/v1/enroll"),
            "MICOLD_EDGE_CA_SHA256" => ca.clone(),
            _ => return None,
        })
    }
}

fn os(items: &[&str]) -> Vec<OsString> {
    items.iter().map(OsString::from).collect()
}

fn bound(rig: &Rig, name: &str) -> String {
    rig.token(CreateToken {
        bound_daemon_id: Some(WireDaemonId::new(name).unwrap()),
        ..CreateToken::default()
    })
}

fn edge_args(rig: &Rig, dir: &Path, name: &str, token: Option<&str>) -> EdgeArgs {
    let token_file = dir.join("token");
    if let Some(token) = token {
        std::fs::write(&token_file, format!("{token}\n")).unwrap();
    }
    let env = env_of(rig.addr.port(), &rig.ca_sha256, name);
    EdgeArgs::parse(
        &os(&[
            "--token-file",
            token_file.to_str().unwrap(),
            "--state-dir",
            dir.join("state").to_str().unwrap(),
        ]),
        &env,
    )
    .unwrap()
}

#[test]
fn a_separate_value_and_a_state_dir_are_read() {
    let env = env_of(1, "AB", "acme");
    let args = EdgeArgs::parse(&os(&["--token-file", "/t", "--state-dir=/s"]), &env).unwrap();
    assert_eq!(args.token_file, Path::new("/t"));
    assert_eq!(args.state_dir, Path::new("/s"));
}

#[test]
fn a_missing_value_an_unknown_argument_and_a_bad_name_are_refused() {
    let env = env_of(1, "AB", "acme");
    let err = EdgeArgs::parse(&os(&["--token-file"]), &env).unwrap_err();
    assert!(err.contains("needs a value"), "{err}");
    let err = EdgeArgs::parse(&os(&["--bogus", "x"]), &env).unwrap_err();
    assert!(err.contains("unknown argument"), "{err}");
    let bad = env_of(1, "AB", "Not A Name!");
    let err = EdgeArgs::parse(&os(&["--token-file", "/t"]), &bad).unwrap_err();
    assert!(err.starts_with("MICOLD_EDGE_NAME"), "{err}");
}

#[tokio::test]
async fn enrolling_with_a_token_bound_to_the_name_keeps_a_key_and_a_certificate() {
    let (rig, dir) = (rig().await, tempfile::tempdir().unwrap());
    let args = edge_args(&rig, dir.path(), "acme", Some(&bound(&rig, "acme")));
    ensure_enrolled(&args).await.unwrap();
    for file in ["edge.key", "edge.crt", "ca.crt"] {
        assert!(args.state_dir.join(file).exists(), "{file}");
    }
    // A restart keeps them: the spent token is not asked for again.
    std::fs::remove_file(&args.token_file).unwrap();
    ensure_enrolled(&args).await.unwrap();
}

#[tokio::test]
async fn a_token_for_another_name_is_refused() {
    let (rig, dir) = (rig().await, tempfile::tempdir().unwrap());
    let args = edge_args(&rig, dir.path(), "acme", Some(&bound(&rig, "other")));
    let err = ensure_enrolled(&args).await.unwrap_err();
    assert!(err.contains("minted for another name"), "{err}");
}

#[tokio::test]
async fn a_failed_enrollment_is_an_error_and_ends_run() {
    let (rig, dir) = (rig().await, tempfile::tempdir().unwrap());
    let args = edge_args(&rig, dir.path(), "acme", None);
    assert!(ensure_enrolled(&args).await.is_err());
    assert!(run(args).await.is_err());
}

#[tokio::test]
async fn an_enrolled_edge_keeps_dialling_an_unreachable_control_site() {
    let (rig, dir) = (rig().await, tempfile::tempdir().unwrap());
    let args = edge_args(&rig, dir.path(), "acme", Some(&bound(&rig, "acme")));
    ensure_enrolled(&args).await.unwrap();
    let ended = tokio::time::timeout(Duration::from_secs(3), run(args)).await;
    assert!(ended.is_err(), "run ended: {ended:?}");
}

#[test]
fn bad_arguments_or_environment_exit_2() {
    let env = env_of(1, "AB", "acme");
    assert_eq!(main_with(&os(&["--bogus", "x"]), &env), 2);
    assert_eq!(main_with(&os(&["--token-file", "/t"]), &|_| None), 2);
}

#[test]
fn a_failed_enrollment_exits_1() {
    let dir = tempfile::tempdir().unwrap();
    let env = env_of(1, "AB", "acme");
    let state = dir.path().join("state");
    let missing = dir.path().join("no-token");
    let args = os(&[
        "--token-file",
        missing.to_str().unwrap(),
        "--state-dir",
        state.to_str().unwrap(),
    ]);
    assert_eq!(main_with(&args, &env), 1);
}

#[test]
fn the_binary_without_arguments_prints_usage_and_exits_2() {
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_micold-daemon"))
        .arg("edge")
        .env_remove("MICOLD_EDGE_NAME")
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("--token-file"), "{stderr}");
}
