//! The daemon loads its configuration file (#1524, US1, contract R8, research D3 and D11).
//!
//! The pure parts (which file, which value wins) run through `config_load` and `DaemonSettings`
//! with an injected environment; what only a process shows (the exit status, the message) runs the
//! real binary.

use std::collections::HashMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use micold_core::platform::daemon_config::Kind;
use micold_daemon::platform::config_load::{
    load_startup, parse_args, DefaultLocations, LoadError, StartupArgs,
};
use micold_daemon::platform::settings::DaemonSettings;
use micold_daemon::sessions::startup_script::worker_file;

const DAEMON_BIN: &str = env!("CARGO_BIN_EXE_micold-daemon-host");

fn config_text(name: &str, extra_daemon: &str, rest: &str) -> String {
    format!(
        "schema = 1\n[daemon]\nname = \"{name}\"\nkind = \"kubernetes\"\n{extra_daemon}\n{rest}\n"
    )
}

fn put(dir: &Path, relative: &str, text: &str) -> PathBuf {
    let file = dir.join(relative);
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, text).unwrap();
    file
}

fn defaults(dir: &Path) -> DefaultLocations {
    DefaultLocations {
        mounted: dir.join("mounted/daemon.toml"),
        data_dir: Some(dir.join("data/daemon.toml")),
    }
}

fn env_of(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<OsString> {
    let map: HashMap<String, OsString> = pairs
        .iter()
        .map(|(k, v)| ((*k).to_string(), OsString::from(*v)))
        .collect();
    move |name| map.get(name).cloned()
}

fn args(list: &[&str]) -> StartupArgs {
    let list: Vec<OsString> = list.iter().map(OsString::from).collect();
    parse_args(&list).expect("valid arguments")
}

fn name_of(startup: &micold_daemon::platform::config_load::Startup) -> String {
    startup.file.config.daemon.name.clone()
}

// --- T014 ---

#[test]
fn the_mounted_file_wins_over_the_one_in_the_data_directory() {
    let dir = tempfile::tempdir().unwrap();
    let data = put(dir.path(), "data/daemon.toml", &config_text("data", "", ""));
    let load = || load_startup(&args(&[]), &env_of(&[]), &defaults(dir.path())).unwrap();
    assert_eq!(load().file.path, data);
    put(
        dir.path(),
        "mounted/daemon.toml",
        &config_text("mounted", "", ""),
    );
    assert_eq!(name_of(&load()), "mounted");
}

// --- #2492 T032: contracts/daemon-startup.md ---

/// #2492, FR-003: no file names no runtime, whatever the environment says.
#[test]
fn no_file_is_an_unsupported_runtime() {
    let dir = tempfile::tempdir().unwrap();
    let error = load_startup(
        &args(&[]),
        &env_of(&[("MICOLD_REPOS_ROOT", "/srv/clones")]),
        &defaults(dir.path()),
    )
    .unwrap_err();
    assert!(error.unsupported_runtime(), "{error}");
    assert!(error.to_string().contains("\"<missing>\""), "{error}");
}

/// Runs the real binary with `data` as its data directory, holding `config` as `daemon.toml` when
/// given, until it exits; its exit code and stderr. A daemon that wrongly starts is killed after
/// 20 s and has no code.
fn refused_start(data: &Path, config: Option<&str>) -> (Option<i32>, String) {
    if let Some(text) = config {
        put(data, "daemon.toml", text);
    }
    refused_run(data, &[])
}

/// [`refused_start`] with `args`.
fn refused_run(data: &Path, args: &[&str]) -> (Option<i32>, String) {
    let run = data.join("run");
    std::fs::create_dir_all(&run).unwrap();
    let mut child = Command::new(DAEMON_BIN)
        .args(args)
        .env("MICOLD_DATA_DIR", data)
        .env("HOME", data)
        .env("XDG_RUNTIME_DIR", &run)
        .env_remove("MICOLD_DAEMON_CONFIG")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
    while child.try_wait().unwrap().is_none() {
        if std::time::Instant::now() > deadline {
            child.kill().unwrap();
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let output = child.wait_with_output().unwrap();
    assert!(
        std::fs::read_dir(&run).unwrap().next().is_none(),
        "the refused daemon left something in its runtime directory: it bound its socket"
    );
    (
        output.status.code(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

/// #2492 FR-004: the subcommands a client ran over SSH are gone, and the usage names none.
#[test]
fn the_real_binary_has_no_remote_subcommand() {
    for sub in [
        "bridge",
        "status",
        "stop",
        "prune",
        "prepare-link",
        "hold-link",
    ] {
        let dir = tempfile::tempdir().unwrap();
        let (code, stderr) = refused_run(dir.path(), &["remote", sub]);
        assert_eq!(code, Some(2), "remote {sub}: {stderr}");
        assert!(stderr.contains("usage: micold-daemon"), "{sub}: {stderr}");
    }
    let dir = tempfile::tempdir().unwrap();
    let (_, help) = refused_run(dir.path(), &["--help"]);
    let usage = help.split_once("usage:").expect("a usage line").1;
    assert!(!usage.contains("remote"), "{help}");
}

#[test]
fn the_real_binary_refuses_another_or_a_missing_runtime_with_exit_2_before_it_binds() {
    let of = |kind: &str| format!("schema = 1\n[daemon]\nname = \"t\"\n{kind}");
    for (config, shown) in [
        (Some(of("kind = \"host\"\n")), "host"),
        (Some(of("kind = \"ssh\"\n")), "ssh"),
        (Some(of("kind = \"container\"\n")), "container"),
        (Some(of("")), "<missing>"),
        (None, "<missing>"),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let (code, stderr) = refused_start(dir.path(), config.as_deref());
        assert_eq!(code, Some(2), "{config:?}: {stderr}");
        assert!(
            stderr.contains(&format!(
                "unsupported runtime \"{shown}\": Kubernetes is the only runtime (see \
                 docs/user-guide/kubernetes-daemons.md)"
            )),
            "{config:?}: {stderr}"
        );
    }
}

#[test]
fn the_real_binary_refuses_a_retired_settings_key_with_exit_2_naming_it_and_the_migration() {
    let config = config_text("t", "", "");
    for (settings, key) in [
        (
            r#"{"settings_version":4,"daemon":{"sandbox":{}}}"#,
            "daemon.sandbox",
        ),
        (
            r#"{"settings_version":4,"container_name":"box"}"#,
            "container_name",
        ),
    ] {
        let dir = tempfile::tempdir().unwrap();
        put(dir.path(), "settings.json", settings);
        let (code, stderr) = refused_start(dir.path(), Some(&config));
        assert_eq!(code, Some(2), "{settings}: {stderr}");
        assert!(
            stderr.contains(&format!(
                "unsupported config: key \"{key}\" in {0} was removed; run micold-daemon config --migrate {0}",
                dir.path().join("settings.json").display()
            )),
            "{settings}: {stderr}"
        );
        assert_eq!(
            std::fs::read_to_string(dir.path().join("settings.json")).unwrap(),
            settings,
            "start-up never changes the file"
        );
    }
}

/// The settings file is the one of `daemon.home`, which the daemon takes as its `HOME` before it
/// looks, not the one of the `HOME` it was started with.
#[test]
fn the_real_binary_refuses_a_retired_settings_key_under_daemon_home() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    let started_in = dir.path().join("started-in");
    std::fs::create_dir_all(&started_in).unwrap();
    let data = if cfg!(target_os = "macos") {
        "Library/Application Support/micold-ai-ide"
    } else {
        ".local/share/micold-ai-ide"
    };
    let settings = put(
        &home,
        &format!("{data}/settings.json"),
        r#"{"settings_version":4,"daemon":{"sandbox":{}}}"#,
    );
    let config = put(
        dir.path(),
        "daemon.toml",
        &config_text("t", &format!("home = \"{}\"", home.display()), ""),
    );
    let run = dir.path().join("run");
    std::fs::create_dir_all(&run).unwrap();
    let mut child = Command::new(DAEMON_BIN)
        .arg("--config")
        .arg(&config)
        .env("HOME", &started_in)
        .env("XDG_RUNTIME_DIR", &run)
        .env_remove("MICOLD_DATA_DIR")
        .env_remove("XDG_DATA_HOME")
        .env_remove("MICOLD_DAEMON_CONFIG")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
    while child.try_wait().unwrap().is_none() {
        if std::time::Instant::now() > deadline {
            child.kill().unwrap();
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let output = child.wait_with_output().unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(2), "{stderr}");
    assert!(
        std::fs::read_dir(&run).unwrap().next().is_none(),
        "the refused daemon bound its socket"
    );
    assert!(stderr.contains(&settings.display().to_string()), "{stderr}");
}

/// A daemon about to go stateless deletes its settings file, so a retired key in it stops nothing
/// (`refuse_retired_settings`). The same file without the confirmations is refused.
#[test]
fn the_real_binary_starts_on_a_retired_settings_key_when_it_is_about_to_go_stateless() {
    use micold_daemon::fleet::migration_files::{CONFIRMED, CONFIRMED_2};

    let dir = tempfile::tempdir().unwrap();
    let settings = put(
        dir.path(),
        "settings.json",
        r#"{"settings_version":4,"daemon":{"sandbox":{}}}"#,
    );
    // An absent socket, so the daemon never reaches a real orchestrator.
    let link = format!(
        "[orchestrator_link]\nenabled = true\nsocket = \"{}\"",
        dir.path().join("no-orchestrator.sock").display()
    );
    let config = put(dir.path(), "daemon.toml", &config_text("t", "", &link));
    let run = dir.path().join("run");
    std::fs::create_dir_all(&run).unwrap();
    let (code, stderr) = refused_start(dir.path(), None);
    assert_eq!(code, Some(2), "not confirmed yet: {stderr}");

    put(dir.path(), &format!("github/{CONFIRMED}"), "1");
    put(dir.path(), &format!("github/{CONFIRMED_2}"), "1");
    let mut child = Command::new(DAEMON_BIN)
        .arg("--config")
        .arg(&config)
        .env("MICOLD_DATA_DIR", dir.path())
        .env("HOME", dir.path())
        .env("XDG_RUNTIME_DIR", &run)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
    let mut exited = None;
    while settings.exists() && exited.is_none() && std::time::Instant::now() < deadline {
        std::thread::sleep(std::time::Duration::from_millis(20));
        exited = child.try_wait().unwrap();
    }
    let _ = child.kill();
    let _ = child.wait();
    assert_eq!(exited, None, "the daemon exited instead of starting");
    assert!(!settings.exists(), "the stateless daemon keeps no settings");
}

#[test]
fn the_config_flag_wins_over_every_default_location() {
    let dir = tempfile::tempdir().unwrap();
    put(
        dir.path(),
        "data/daemon.toml",
        &config_text("from-default", "", ""),
    );
    let chosen = put(
        dir.path(),
        "elsewhere/mine.toml",
        &config_text("from-flag", "", ""),
    );
    let startup = load_startup(
        &args(&["--config", chosen.to_str().unwrap()]),
        &env_of(&[]),
        &defaults(dir.path()),
    )
    .unwrap();
    assert_eq!(name_of(&startup), "from-flag");
    assert_eq!(startup.file.path, chosen);
}

#[test]
fn a_config_flag_naming_a_missing_file_is_fatal() {
    let dir = tempfile::tempdir().unwrap();
    let missing = dir.path().join("nope.toml");
    let error = load_startup(
        &args(&[
            "--config",
            missing.to_str().unwrap(),
            "--kind",
            "kubernetes",
        ]),
        &env_of(&[]),
        &defaults(dir.path()),
    )
    .unwrap_err();
    assert!(error.to_string().contains("nope.toml"), "{error}");
}

#[test]
fn an_invalid_file_is_fatal_and_the_message_has_file_line_and_column() {
    let dir = tempfile::tempdir().unwrap();
    let file = put(
        dir.path(),
        "bad.toml",
        "schema = 1\n[daemon]\nname = 3\nkind = \"kubernetes\"\n",
    );
    let error = load_startup(
        &args(&["--config", file.to_str().unwrap()]),
        &env_of(&[]),
        &defaults(dir.path()),
    )
    .unwrap_err();
    assert!(
        matches!(error, LoadError::Invalid(_)),
        "an invalid file is its own error: {error}"
    );
    assert!(
        error.to_string().contains("bad.toml:3:8"),
        "the message names file, line and column of the bad value: {error}"
    );
}

/// Spec 2286 US3 s1 to s3: an absent, 1 or 4 `session.max_depth` loads; 0 and 5 stop start-up (V20).
#[test]
fn max_depth_outside_one_to_four_stops_startup_and_the_rest_loads() {
    let dir = tempfile::tempdir().unwrap();
    let load = |name: &str, rest: &str| {
        let file = put(dir.path(), name, &config_text("t", "", rest));
        load_startup(
            &args(&["--config", file.to_str().unwrap()]),
            &env_of(&[]),
            &defaults(dir.path()),
        )
    };
    for (rest, expected) in [
        ("", 3),
        ("[session]\nmax_depth = 1\n", 1),
        ("[session]\nmax_depth = 4\n", 4),
    ] {
        let startup = load("ok.toml", rest).unwrap_or_else(|e| panic!("{rest:?} loads: {e}"));
        let file = startup.file;
        assert_eq!(file.config.session.max_depth().get(), expected, "{rest:?}");
    }
    for bad in ["0", "5"] {
        let error = load("bad.toml", &format!("[session]\nmax_depth = {bad}\n")).unwrap_err();
        assert!(matches!(error, LoadError::Invalid(_)), "{error}");
        assert!(
            error
                .to_string()
                .contains("`session.max_depth` must be a whole number from 1 to 4"),
            "{error}"
        );
    }
}

#[test]
fn unknown_or_incomplete_arguments_are_refused() {
    for bad in [&["--config"][..], &["--kind", "mainframe"], &["--wat"]] {
        let list: Vec<OsString> = bad.iter().map(OsString::from).collect();
        assert!(parse_args(&list).is_err(), "{bad:?}");
    }
}

#[test]
fn a_failed_start_with_the_config_flag_exits_non_zero_and_says_why_on_stderr() {
    let dir = tempfile::tempdir().unwrap();
    let missing = dir.path().join("nope.toml");
    let output = Command::new(DAEMON_BIN)
        .arg("--config")
        .arg(&missing)
        .env("HOME", dir.path())
        .env("XDG_DATA_HOME", dir.path().join("data"))
        .env("XDG_RUNTIME_DIR", dir.path().join("run"))
        .env_remove("MICOLD_DAEMON_CONFIG")
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("fatal") && stderr.contains("nope.toml"),
        "{stderr}"
    );
}

// --- T088 ---

#[test]
fn a_nested_daemon_refuses_the_default_location_and_names_the_flag() {
    let dir = tempfile::tempdir().unwrap();
    put(
        dir.path(),
        "data/daemon.toml",
        &config_text("outer", "", ""),
    );
    let error = load_startup(
        &args(&[]),
        &env_of(&[("MICOLD_DAEMON_CONFIG", "/run/micold/config/daemon.toml")]),
        &defaults(dir.path()),
    )
    .unwrap_err();
    assert!(matches!(error, LoadError::Nested), "{error}");
    assert!(error.to_string().contains("--config"), "{error}");
    // With the flag it starts, whatever the variable says.
    let own = put(dir.path(), "own.toml", &config_text("inner", "", ""));
    let startup = load_startup(
        &args(&["--config", own.to_str().unwrap()]),
        &env_of(&[("MICOLD_DAEMON_CONFIG", "/x")]),
        &defaults(dir.path()),
    )
    .unwrap();
    assert_eq!(name_of(&startup), "inner");
}

#[test]
fn the_real_binary_of_a_nested_daemon_exits_naming_the_flag() {
    let dir = tempfile::tempdir().unwrap();
    let output = Command::new(DAEMON_BIN)
        .env("MICOLD_DAEMON_CONFIG", "/run/micold/config/daemon.toml")
        .env("HOME", dir.path())
        .env("XDG_DATA_HOME", dir.path().join("data"))
        .env("XDG_RUNTIME_DIR", dir.path().join("run"))
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("--config"), "{stderr}");
}

// --- T015: the file wins over the variables ---

const FILE_SETS_EVERYTHING: &str = r#"
schema = 1
[daemon]
name = "all"
kind = "kubernetes"
data_dir = "/file/data"
home = "/file/home"
time_zone = "Europe/Berlin"
idle_stop = 90
log = "debug"
[listen]
tcp = "127.0.0.1:7001"
[auth]
client_token_file = "/file/token"
[storage]
clone_root = "/file/repos"
"#;

const ENV_SETS_EVERYTHING: &[(&str, &str)] = &[
    ("MICOLD_DATA_DIR", "/env/data"),
    ("MICOLD_HOME", "/env/home"),
    ("TZ", "UTC"),
    ("MICOLD_IMAGE_REFERENCE", "env/image:2"),
    ("MICOLD_IDLE_STOP", "5m"),
    ("MICOLD_LOG", "trace"),
    ("MICOLD_LISTEN_ADDR", "0.0.0.0:9"),
    ("MICOLD_TOKEN_PATH", "/env/token"),
    ("MICOLD_REPOS_ROOT", "/env/repos"),
];

fn parsed(text: &str) -> micold_core::platform::daemon_config::DaemonConfig {
    micold_core::platform::daemon_config::diagnose(text, "t.toml")
        .0
        .unwrap_or_else(|| panic!("the fixture must be valid"))
}

#[test]
fn every_value_the_file_sets_beats_the_variable_for_it() {
    let config = parsed(FILE_SETS_EVERYTHING);
    let s = DaemonSettings::resolve(Some(&config), &env_of(ENV_SETS_EVERYTHING));
    assert_eq!(s.kind, Some(Kind::Kubernetes));
    assert_eq!(s.data_dir, Some("/file/data".into()));
    assert_eq!(s.home, Some("/file/home".into()));
    assert_eq!(s.time_zone.as_deref(), Some("Europe/Berlin"));
    assert_eq!(s.idle_stop.as_deref(), Some("90s"));
    assert_eq!(s.log.as_deref(), Some("debug"));
    assert_eq!(s.listen_tcp.as_deref(), Some("127.0.0.1:7001"));
    assert_eq!(s.token_file, Some("/file/token".into()));
    assert_eq!(s.clone_root, Some("/file/repos".into()));
}

#[test]
fn every_value_the_file_leaves_out_comes_from_the_variable() {
    let config = parsed(&config_text("bare", "", ""));
    let s = DaemonSettings::resolve(Some(&config), &env_of(ENV_SETS_EVERYTHING));
    assert_eq!(s.data_dir, Some("/env/data".into()));
    assert_eq!(s.home, Some("/env/home".into()));
    assert_eq!(s.time_zone.as_deref(), Some("UTC"));
    assert_eq!(s.image, "env/image:2");
    assert_eq!(s.idle_stop.as_deref(), Some("5m"));
    assert_eq!(s.log.as_deref(), Some("trace"));
    assert_eq!(s.listen_tcp.as_deref(), Some("0.0.0.0:9"));
    assert_eq!(s.token_file, Some("/env/token".into()));
    assert_eq!(s.clone_root, Some("/env/repos".into()));
}

#[test]
fn with_no_file_the_variables_are_all_there_is() {
    let s = DaemonSettings::resolve(None, &env_of(ENV_SETS_EVERYTHING));
    assert_eq!(s.kind, None);
    assert_eq!(s.image, "env/image:2");
    assert_eq!(s.idle_stop.as_deref(), Some("5m"));
    let none = DaemonSettings::resolve(None, &env_of(&[]));
    assert_eq!(none, DaemonSettings::default());
}

#[test]
fn the_idle_stop_words_map_to_the_notation_the_idle_rule_reads() {
    for (written, expected) in [("\"off\"", "off"), ("\"default\"", ""), ("45", "45s")] {
        let config = parsed(&config_text("i", &format!("idle_stop = {written}"), ""));
        let s = DaemonSettings::resolve(Some(&config), &env_of(&[("MICOLD_IDLE_STOP", "9s")]));
        assert_eq!(s.idle_stop.as_deref(), Some(expected), "{written}");
    }
}

// --- T015a ---

#[test]
fn a_daemon_with_a_file_has_a_credential_root_with_no_image_token_or_pod_variable() {
    use micold_daemon::access::git_credential::credential_root_of;
    let config = parsed(&config_text("k", "", ""));
    let settings = DaemonSettings::resolve(Some(&config), &env_of(&[]));
    assert!(credential_root_of(&settings).is_some());
}

#[test]
fn without_a_file_the_old_inference_still_decides() {
    use micold_daemon::access::git_credential::credential_root_of;
    let image = DaemonSettings::resolve(None, &env_of(&[("MICOLD_IMAGE_REFERENCE", "x/y:1")]));
    assert!(credential_root_of(&image).is_some());
    assert_eq!(
        credential_root_of(&DaemonSettings::resolve(None, &env_of(&[]))),
        None
    );
}

/// #2996 R12: what the listener writes of a project's values with a worker's pod is what its daemon
/// reads at each start; what cannot be read is no script and no variable, and stops nothing.
#[test]
fn a_workers_daemon_reads_the_values_of_its_pod_beside_its_own_file() {
    use micold_core::fleet::provisioning::worker_file::WorkerFile;
    let dir = tempfile::tempdir().unwrap();
    let config = put(dir.path(), "daemon.toml", &config_text("w", "", ""));
    assert_eq!(worker_file(&config), WorkerFile::default(), "no worker");
    let written = WorkerFile {
        hold_resume: true,
        settings_source: Some("ab12".into()),
        startup_script: Some("#!/bin/sh\necho \"$CACHE\"\n".into()),
        env: [("CACHE".to_owned(), "/c d".to_owned())].into(),
        ..WorkerFile::default()
    };
    put(dir.path(), "worker.toml", &written.to_text());
    assert_eq!(worker_file(&config), written);
    for text in ["not toml [", "startup_script = 1\n"] {
        put(dir.path(), "worker.toml", text);
        assert_eq!(worker_file(&config), WorkerFile::default(), "{text}");
    }
}
