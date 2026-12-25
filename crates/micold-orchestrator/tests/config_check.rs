//! `micold-daemon config check` (#1523, contracts/daemon-config.md §4): exit 0 with the resolved
//! view, exit 2 with `file:line:column: message` per error, never a secret's content.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const DAEMON_BIN: &str = env!("CARGO_BIN_EXE_micold-daemon");

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../micold-core/tests/fixtures/daemon_config")
        .join(name)
}

fn check(args: &[&str]) -> Output {
    Command::new(DAEMON_BIN)
        .arg("config")
        .arg("check")
        .args(args)
        .output()
        .unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

#[test]
fn a_valid_file_exits_zero_and_prints_the_resolved_view() {
    let expected = [
        (
            "host.toml",
            ["daemon: This computer (host)", "listen: socket auto"],
        ),
        (
            "ssh.toml",
            [
                "daemon: build-box (ssh)",
                "storage.clone_root: /home/jaro/src",
            ],
        ),
        (
            "container.toml",
            [
                "daemon: podman-sandbox (container)",
                "session.env: RUST_LOG=info",
            ],
        ),
        (
            "kubernetes.toml",
            [
                "daemon: k8s-dev (kubernetes)",
                "storage.clone_root: /data/repos",
            ],
        ),
    ];
    for (name, lines) in expected {
        let file = fixture(name);
        let output = check(&[file.to_str().unwrap()]);
        assert_eq!(
            output.status.code(),
            Some(0),
            "{name}: {}",
            text(&output.stderr)
        );
        let stdout = text(&output.stdout);
        assert!(stdout.contains("schema: 1"), "{name}: {stdout}");
        for line in lines {
            assert!(
                stdout.contains(line),
                "{name}: missing `{line}` in {stdout}"
            );
        }
    }
}

#[test]
fn a_warning_only_file_exits_zero_and_prints_the_resolved_view() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("daemon.toml");
    std::fs::write(
        &file,
        "schema = 1\n[daemon]\nname = \"t\"\nkind = \"kubernetes\"\n\
         [[ai.cli]]\nid = \"pi\"\nversion = \"1.2.3\"\n",
    )
    .unwrap();
    let output = check(&[file.to_str().unwrap()]);
    let stderr = text(&output.stderr);
    assert!(stderr.contains("warning: "), "{stderr}");
    assert_eq!(output.status.code(), Some(0), "{stderr}");
    assert!(text(&output.stdout).contains("daemon: t (host)"));
}

#[test]
fn the_resolved_view_fills_defaults_and_marks_missing_secrets() {
    let file = fixture("container.toml");
    let output = check(&[file.to_str().unwrap()]);
    let stdout = text(&output.stdout);
    assert!(stdout.contains("idle_stop: default"), "{stdout}");
    assert!(stdout.contains("(missing)"), "{stdout}");
    assert!(
        stdout.contains("github.token acme-org: host github.com"),
        "{stdout}"
    );
}

#[test]
fn an_invalid_file_exits_two_with_a_positioned_error_and_prints_no_view() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("daemon.toml");
    std::fs::write(
        &file,
        "schema = 1\n[daemon]\nname = \"t\"\nkind = \"kubernetes\"\nlistne = 1\n",
    )
    .unwrap();
    let output = check(&[file.to_str().unwrap()]);
    assert_eq!(output.status.code(), Some(2));
    let stderr = text(&output.stderr);
    assert!(
        stderr.contains(&format!(
            "{}:5:1: unknown key \"listne\" in [daemon]",
            file.display()
        )),
        "{stderr}"
    );
    assert!(text(&output.stdout).is_empty());
}

/// Spec 2286: `config check` prints the maximum depth in force, 3 when the file sets none.
#[test]
fn the_resolved_view_prints_the_max_depth() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("daemon.toml");
    for (rest, shown) in [("", "3"), ("[session]\nmax_depth = 2\n", "2")] {
        std::fs::write(
            &file,
            format!("schema = 1\n[daemon]\nname = \"t\"\nkind = \"kubernetes\"\n{rest}"),
        )
        .unwrap();
        let output = check(&[file.to_str().unwrap()]);
        assert_eq!(output.status.code(), Some(0));
        let stdout = text(&output.stdout);
        assert!(
            stdout.contains(&format!("session.max_depth: {shown}\n")),
            "{stdout}"
        );
    }
}

#[test]
fn every_semantic_error_is_printed() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("daemon.toml");
    std::fs::write(
        &file,
        "schema = 1\n[daemon]\nname = \"t\"\nkind = \"kubernetes\"\n[session.env]\nPATH = \"x\"\n\
         [[projects]]\npath = \"rel\"\n",
    )
    .unwrap();
    let output = check(&[file.to_str().unwrap()]);
    assert_eq!(output.status.code(), Some(2));
    let stderr = text(&output.stderr);
    assert!(stderr.contains("`PATH` is reserved"), "{stderr}");
    assert!(stderr.contains("must be an absolute path"), "{stderr}");
}

#[test]
fn a_newer_schema_exits_two_naming_both_versions() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("daemon.toml");
    std::fs::write(&file, "schema = 7\n").unwrap();
    let output = check(&[file.to_str().unwrap()]);
    assert_eq!(output.status.code(), Some(2));
    let stderr = text(&output.stderr);
    assert!(
        stderr.contains("schema 7") && stderr.contains("schema 1"),
        "{stderr}"
    );
}

#[test]
fn a_kind_that_differs_from_the_file_is_an_error() {
    let file = fixture("host.toml");
    let output = check(&[file.to_str().unwrap(), "--kind", "container"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(text(&output.stderr).contains("daemon.kind"));
    let output = check(&[file.to_str().unwrap(), "--kind", "host"]);
    assert_eq!(output.status.code(), Some(0));
}

#[test]
fn files_flag_refuses_a_missing_required_file() {
    let file = fixture("host.toml");
    let output = check(&[file.to_str().unwrap(), "--files"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(text(&output.stderr).contains("startup.sh does not exist"));
}

#[test]
fn a_missing_config_file_exits_two() {
    let output = check(&["/nonexistent/daemon.toml"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(text(&output.stderr).contains("cannot read"));
}

#[cfg(unix)]
#[test]
fn a_secrets_content_is_never_printed() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let secret = dir.path().join("tok");
    std::fs::write(&secret, "s3cr3t-value\n").unwrap();
    std::fs::set_permissions(&secret, std::fs::Permissions::from_mode(0o600)).unwrap();
    let file = dir.path().join("daemon.toml");
    std::fs::write(
        &file,
        format!(
            "schema = 1\n[daemon]\nname = \"t\"\nkind = \"kubernetes\"\n\
             [[github.tokens]]\nname = \"a\"\ntoken_file = \"{}\"\n",
            secret.display()
        ),
    )
    .unwrap();
    let output = check(&[file.to_str().unwrap(), "--files"]);
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    let stdout = text(&output.stdout);
    assert!(
        stdout.contains(&format!("{} (readable, 0600)", secret.display())),
        "{stdout}"
    );
    assert!(!stdout.contains("s3cr3t-value") && !text(&output.stderr).contains("s3cr3t-value"));
}

#[test]
fn a_bad_command_prints_usage_and_exits_two() {
    let output = Command::new(DAEMON_BIN)
        .args(["config", "nope"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2));
    assert!(text(&output.stderr).contains("usage:"));
}

#[test]
fn bad_arguments_print_a_usage_message_and_exit_two() {
    let file = fixture("host.toml");
    let file = file.to_str().unwrap();
    let cases: [&[&str]; 4] = [
        &[file, "--kind", "bogus"],
        &[file, "--kind"],
        &[file, "--bogus"],
        &[file, file],
    ];
    for args in cases {
        let output = check(args);
        let stderr = text(&output.stderr);
        assert_eq!(output.status.code(), Some(2), "{args:?}: {stderr}");
        assert!(stderr.contains("kind"), "{args:?}: {stderr}");
        assert!(text(&output.stdout).is_empty(), "{args:?}");
    }
}

fn check_text(body: &str) -> Output {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("daemon.toml");
    std::fs::write(
        &file,
        format!("schema = 1\n[daemon]\nname = \"t\"\nkind = \"kubernetes\"\n{body}"),
    )
    .unwrap();
    check(&[file.to_str().unwrap()])
}

#[test]
fn a_valid_orchestrator_table_exits_zero_and_an_invalid_one_exits_two_with_a_position() {
    let valid = check_text(
        "[orchestrator]\nurl = \"https://o\"\ncert_file = \"/s/c\"\nkey_file = \"/s/k\"\n",
    );
    assert_eq!(valid.status.code(), Some(0), "{}", text(&valid.stderr));
    assert!(text(&valid.stdout).contains("orchestrator.url: https://o"));

    let invalid =
        check_text("[orchestrator]\nurl = \"http://o\"\nenrollment_token_file = \"/s/t\"\n");
    assert_eq!(invalid.status.code(), Some(2));
    let stderr = text(&invalid.stderr);
    assert!(stderr.contains("daemon.toml:6:7:"), "{stderr}");
    assert!(stderr.contains("https"), "{stderr}");
}

#[cfg(unix)]
#[test]
fn orchestrator_files_missing_file_exits_two_and_no_secret_is_printed() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let token = dir.path().join("tok");
    std::fs::write(&token, "s3cr3t-orch-token\n").unwrap();
    std::fs::set_permissions(&token, std::fs::Permissions::from_mode(0o600)).unwrap();
    let file = dir.path().join("daemon.toml");
    let body = |ca: &str| {
        format!(
            "schema = 1\n[daemon]\nname = \"t\"\nkind = \"kubernetes\"\n\
             [orchestrator]\nurl = \"https://o\"\nca_file = \"{ca}\"\n\
             enrollment_token_file = \"{}\"\n",
            token.display()
        )
    };
    std::fs::write(&file, body("/nonexistent/ca.pem")).unwrap();
    let output = check(&[file.to_str().unwrap(), "--files"]);
    assert_eq!(output.status.code(), Some(2));
    let (stdout, stderr) = (text(&output.stdout), text(&output.stderr));
    assert!(stderr.contains("/nonexistent/ca.pem"), "{stderr}");
    assert!(!stdout.contains("s3cr3t-orch-token") && !stderr.contains("s3cr3t-orch-token"));
    let ca = dir.path().join("ca.pem");
    std::fs::write(&ca, "ca-content").unwrap();
    std::fs::write(&file, body(ca.to_str().unwrap())).unwrap();
    let output = check(&[file.to_str().unwrap(), "--files"]);
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    let stdout = text(&output.stdout);
    assert!(
        stdout.contains(&format!("{} (readable, 0600)", token.display())),
        "{stdout}"
    );
    assert!(
        !stdout.contains("s3cr3t-orch-token")
            && !text(&output.stderr).contains("s3cr3t-orch-token")
    );
}

#[test]
fn an_orchestrator_certificate_without_a_key_exits_two_at_the_certificate() {
    let output = check_text("[orchestrator]\nurl = \"https://o\"\ncert_file = \"/s/c\"\n");
    assert_eq!(output.status.code(), Some(2));
    let stderr = text(&output.stderr);
    assert!(
        stderr.contains("daemon.toml:7:1:") && stderr.contains("key_file"),
        "{stderr}"
    );
}

#[test]
fn an_orchestrator_url_with_credentials_exits_two_without_echoing_the_password() {
    let output = check_text(
        "[orchestrator]\nurl = \"https://u:hunter2@h\"\nenrollment_token_file = \"/s/t\"\n",
    );
    assert_eq!(output.status.code(), Some(2));
    let (stdout, stderr) = (text(&output.stdout), text(&output.stderr));
    assert!(stderr.contains("daemon.toml:6:7:"), "{stderr}");
    assert!(!stdout.contains("hunter2") && !stderr.contains("hunter2"));
}

#[test]
fn orchestrator_link_empty_socket_unknown_key_and_valid_table() {
    let valid = check_text("[orchestrator_link]\nenabled = true\nsocket = \"/run/o.sock\"\n");
    assert_eq!(valid.status.code(), Some(0), "{}", text(&valid.stderr));

    let empty = check_text("[orchestrator_link]\nenabled = true\nsocket = \"\"\n");
    assert_eq!(empty.status.code(), Some(2));
    let stderr = text(&empty.stderr);
    assert!(stderr.contains("daemon.toml:7:10:"), "{stderr}");
    assert!(stderr.contains("orchestrator_link.socket"), "{stderr}");

    let unknown = check_text("[orchestrator_link]\nbogus = 1\n");
    assert_eq!(unknown.status.code(), Some(2));
    assert!(text(&unknown.stderr).contains("bogus"));
}

#[test]
fn both_link_carriers_exit_two_naming_both_tables() {
    let both = check_text(
        "[orchestrator]\nurl = \"https://o\"\ncert_file = \"/s/c\"\nkey_file = \"/s/k\"\n\
         [orchestrator_link]\nenabled = true\n",
    );
    assert_eq!(both.status.code(), Some(2));
    let stderr = text(&both.stderr);
    assert!(
        stderr.contains("[orchestrator]") && stderr.contains("[orchestrator_link]"),
        "{stderr}"
    );
}

/// #1952 (quickstart §A step 2): the resolved view names the provider and the credential file's
/// path and state, never the content.
#[test]
fn the_resolved_view_shows_a_claude_provider_and_its_file_path_without_content() {
    let dir = tempfile::tempdir().unwrap();
    let key = dir.path().join("foundry.key");
    std::fs::write(&key, "foundry-secret-value-1952\n").unwrap();
    let file = dir.path().join("daemon.toml");
    std::fs::write(
        &file,
        format!(
            "schema = 1\n[daemon]\nname = \"t\"\nkind = \"kubernetes\"\n\
             [[ai.cli]]\nid = \"claude_code\"\nprovider = \"foundry\"\nprovider_file = '{}'\n",
            key.display()
        ),
    )
    .unwrap();
    let output = check(&[file.to_str().unwrap()]);
    let stdout = text(&output.stdout);
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    assert!(stdout.contains("provider foundry"), "{stdout}");
    assert!(stdout.contains(&key.display().to_string()), "{stdout}");
    assert!(!stdout.contains("foundry-secret-value-1952"), "{stdout}");
    assert!(!text(&output.stderr).contains("foundry-secret-value-1952"));
}

/// `micold-daemon orchestrator config check`, which the kind suite runs in the orchestrator pod
/// (`crates/micold-e2e/tests/auth/ops.rs`): each fault of `[auth]` is named, no secret is shown.
#[test]
fn the_orchestrator_check_names_each_auth_fault_and_a_non_loopback_bind_without_a_provider() {
    let dir = tempfile::tempdir().unwrap();
    let secret = dir.path().join("secret");
    std::fs::write(&secret, "s3cr3t-client-secret\n").unwrap();
    let orchestrator_check = |auth: &str, api_addr: &str| {
        let file = dir.path().join("orchestrator.toml");
        let head = "schema = 1\n[daemon]\nname = \"o\"\nkind = \"kubernetes\"\n";
        std::fs::write(&file, format!("{head}{auth}")).unwrap();
        Command::new(DAEMON_BIN)
            .args(["orchestrator", "config", "check", "--config"])
            .arg(&file)
            .args(["--api-addr", api_addr])
            .output()
            .unwrap()
    };
    let auth = |uri: &str, secret_file: &Path| {
        format!(
            "[auth]\ncallback_url = \"https://o.example/auth/callback\"\n\
             redirect_uris = [\"{uri}\"]\n[auth.providers.github]\nclient_id = \"id\"\n\
             client_secret_file = \"{}\"\n",
            secret_file.display()
        )
    };
    let sound = orchestrator_check(&auth("https://app.example/in", &secret), "0.0.0.0:8730");
    assert!(sound.status.success(), "{}", text(&sound.stderr));

    let faulty = orchestrator_check(
        &auth("http://app.example/in", &dir.path().join("missing")),
        "127.0.0.1:8730",
    );
    assert!(!faulty.status.success());
    let report = text(&faulty.stderr);
    for key in [
        "auth.redirect_uris",
        "auth.providers.github.client_secret_file",
    ] {
        assert!(report.contains(key), "{key} missing from:\n{report}");
    }
    assert!(!report.contains("s3cr3t-client-secret"), "{report}");

    let open = orchestrator_check("", "0.0.0.0:8730");
    assert!(!open.status.success());
    let report = text(&open.stderr);
    assert!(report.contains("auth.providers"), "{report}");
}
