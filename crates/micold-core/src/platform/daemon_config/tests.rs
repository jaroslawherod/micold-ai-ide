//! Tests of the daemon configuration schema: the four contract examples, defaults per kind, rules
//! V1–V19 (one test each, asserting the error names `file:line:col` and the key) and SC-005.

use std::path::PathBuf;

use super::*;

const ORIGIN: &str = "daemon.toml";

const HOST: &str = include_str!("../../../tests/fixtures/daemon_config/host.toml");
const SSH: &str = include_str!("../../../tests/fixtures/daemon_config/ssh.toml");
const CONTAINER: &str = include_str!("../../../tests/fixtures/daemon_config/container.toml");
const KUBERNETES: &str = include_str!("../../../tests/fixtures/daemon_config/kubernetes.toml");

const HOST_HEAD: &str =
    "schema = 1\n[daemon]\nname = \"t\"\nkind = \"host\"\n[listen]\nsocket = \"auto\"\n";
const CONTAINER_HEAD: &str = "schema = 1\n[daemon]\nname = \"t\"\nkind = \"container\"\n\
    [listen]\ntcp = \"127.0.0.1:7000\"\n[auth]\nclient_token_file = \"/run/t\"\n";

fn host(body: &str) -> String {
    format!("{HOST_HEAD}{body}")
}

fn container(body: &str) -> String {
    format!("{CONTAINER_HEAD}{body}")
}

fn ok(text: &str) -> DaemonConfig {
    parse(text, ORIGIN).unwrap_or_else(|errors| panic!("expected a valid file: {errors:#?}"))
}

fn errors(text: &str) -> Vec<ConfigError> {
    match parse(text, ORIGIN) {
        Err(errors) => errors,
        Ok(_) => panic!("expected errors for:\n{text}"),
    }
}

/// The one error of `rule` whose message or key names `needle`, which must sit at exactly
/// `key`, `line:column`.
fn expect(
    text: &str,
    rule: &str,
    needle: &str,
    key: &str,
    line: usize,
    column: usize,
) -> ConfigError {
    let all = errors(text);
    let error = all
        .iter()
        .find(|e| e.rule == rule && (e.message.contains(needle) || e.key.contains(needle)))
        .cloned()
        .unwrap_or_else(|| panic!("no {rule} error naming {needle:?} in {all:#?}"));
    assert_eq!(error.key, key, "{rule} key of {error}");
    assert_eq!(
        (error.line, error.column),
        (line, column),
        "{rule} position of {error}"
    );
    error
}

fn line_of(text: &str, needle: &str) -> usize {
    text.lines().position(|l| l.contains(needle)).unwrap() + 1
}

// --- T006: the four contract examples and defaults ---

#[test]
fn the_four_contract_examples_parse() {
    for (kind, text) in [
        (Kind::Host, HOST),
        (Kind::Ssh, SSH),
        (Kind::Container, CONTAINER),
        (Kind::Kubernetes, KUBERNETES),
    ] {
        assert_eq!(ok(text).daemon.kind, kind, "{kind:?} example");
    }
}

#[test]
fn the_host_example_uses_the_machine_sign_in_and_keeps_its_fields() {
    let config = ok(HOST);
    assert_eq!(config.schema, 1);
    assert_eq!(config.github.tokens[0].name, "acme-org");
    assert_eq!(
        config.github.tokens[0].repos,
        Some(vec![RepoPattern::Owner("acme".into())])
    );
    assert_eq!(config.ai.default, Some(CliId::ClaudeCode));
    assert_eq!(config.ai.cli[0].use_machine_sign_in, Some(true));
    assert_eq!(config.git.isolate_host_helpers, Some(false));
}

#[test]
fn defaults_for_a_host_daemon() {
    let view = resolved_view(&ok(&host("")));
    assert_eq!(view.idle_stop, IdleStopSetting::Default);
    assert_eq!(view.log, "info");
    assert!(!view.git.isolate_host_helpers);
    assert!(view.git.ssh_to_https);
    assert_eq!(view.ssh_dir, None);
    assert_eq!(view.listen, Some(Listen::Socket(SocketSpec::Auto)));
    assert!(view.data_dir.is_some());
}

#[test]
fn defaults_for_an_ssh_daemon() {
    let text = "schema = 1\n[daemon]\nname = \"b\"\nkind = \"ssh\"\nhome = \"/home/jaro\"\n";
    let view = resolved_view(&ok(text));
    assert_eq!(
        view.data_dir,
        Some(PathBuf::from("/home/jaro/.local/share/micold-ai-ide"))
    );
    assert_eq!(view.listen, Some(Listen::Socket(SocketSpec::Auto)));
}

#[test]
fn defaults_for_a_container_daemon() {
    let view = resolved_view(&ok(&container("")));
    assert_eq!(view.data_dir, Some(PathBuf::from("/var/lib/micold-ai-ide")));
    assert_eq!(view.idle_stop, IdleStopSetting::Default);
    assert!(view.git.isolate_host_helpers);
    assert_eq!(view.ssh_dir, Some(PathBuf::from("/run/micold/ssh")));
}

#[test]
fn defaults_for_a_kubernetes_daemon() {
    let text = CONTAINER_HEAD.replace("container", "kubernetes");
    let view = resolved_view(&ok(&text));
    assert_eq!(view.idle_stop, IdleStopSetting::Off);
    assert!(view.git.isolate_host_helpers);
    assert_eq!(view.clone_root, Some(PathBuf::from("/data/repos")));
}

#[test]
fn defaults_for_tokens_clis_and_startup() {
    let body = "[[github.tokens]]\nname = \"a\"\ntoken_file = \"/s/a\"\n\
        [[ai.cli]]\nid = \"codex\"\n[startup]\nscript_file = \"/s.sh\"\n";
    let view = resolved_view(&ok(&host(body)));
    assert_eq!(view.tokens[0].host, "github.com");
    assert_eq!(view.tokens[0].repos, None);
    assert!(view.ai_cli[0].enabled);
    let startup = view.startup.unwrap();
    assert_eq!(startup.timeout_secs, 300);
    assert_eq!(startup.on_failure, OnFailure::Refuse);
    assert_eq!(startup.run, RunPolicy::EveryStart);
    assert!(startup.export_env);
    let shell = "/bin/sh";
    assert_eq!(startup.shell, PathBuf::from(shell));
}

#[test]
fn a_token_host_can_be_a_base_url() {
    let body =
        "[[github.tokens]]\nname = \"a\"\ntoken_file = \"/s/a\"\nhost = \"http://127.0.0.1:9\"\n";
    let view = resolved_view(&ok(&host(body)));
    assert_eq!(view.tokens[0].host, "http://127.0.0.1:9");
}

#[test]
fn the_resolved_view_shows_a_missing_secret_as_missing() {
    let body = "[[github.tokens]]\nname = \"a\"\ntoken_file = \"/nonexistent/a\"\n";
    let text = resolved_view(&ok(&host(body))).to_string();
    assert!(text.contains("/nonexistent/a (missing)"), "{text}");
}

#[cfg(unix)]
#[test]
fn the_resolved_view_shows_a_readable_secret_with_its_mode() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("tok");
    std::fs::write(&file, "s3cr3t-value\n").unwrap();
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o600)).unwrap();
    let body = format!(
        "[[github.tokens]]\nname = \"a\"\ntoken_file = \"{}\"\n",
        file.display()
    );
    let text = resolved_view(&ok(&host(&body))).to_string();
    assert!(
        text.contains(&format!("{} (readable, 0600)", file.display())),
        "{text}"
    );
    assert!(!text.contains("s3cr3t-value"));
}

/// #1524 T016a/T089: where modes are not checked (Windows) the diagnostic says so instead of
/// printing a mode.
#[test]
fn a_secret_whose_mode_is_not_checked_says_acl_not_checked() {
    let status = SecretStatus {
        path: "C:/secrets/token".into(),
        state: SecretState::Readable { mode: None },
    };
    let text = status.to_string();
    assert!(text.contains("readable, ACL not checked"), "{text}");
}

// --- T007: V1-V19 ---

#[test]
fn v1_an_unknown_key_names_file_line_column_key_and_table() {
    let text = HOST_HEAD.replace("[daemon]\nname", "[daemon]\nlistne = 1\nname");
    let error = expect(&text, "V1", "listne", "listne", 3, 1);
    assert_eq!(error.line, line_of(&text, "listne"));
    assert_eq!(error.column, 1);
    assert!(
        error.message.contains("unknown key \"listne\" in [daemon]"),
        "{error}"
    );
    assert!(error.to_string().starts_with("daemon.toml:"), "{error}");
}

#[test]
fn v1_an_unknown_key_in_an_array_table_is_refused() {
    let text = host("[[projects]]\npath = \"/p\"\nbogus = true\n");
    let error = expect(&text, "V1", "bogus", "bogus", 9, 1);
    assert_eq!(error.line, line_of(&text, "bogus"));
    assert!(error.message.contains("[[projects]]"), "{error}");
}

#[test]
fn v1_an_unknown_top_level_key_is_refused() {
    let text = host("extra = 1\n");
    expect(&text, "V1", "extra", "extra", 7, 1);
}

#[test]
fn v1_the_retired_git_base_key_is_refused() {
    expect(
        &host("[git]\nbase = \"https://x\"\n"),
        "V1",
        "base",
        "base",
        8,
        1,
    );
}

#[test]
fn v2_a_missing_schema_is_refused() {
    let text = HOST_HEAD.replace("schema = 1\n", "");
    expect(&text, "V2", "schema", "schema", 1, 1);
}

#[test]
fn v2_a_newer_schema_names_both_versions() {
    let text = HOST_HEAD.replace("schema = 1", "schema = 2");
    let error = expect(&text, "V2", "schema", "schema", 1, 10);
    assert!(
        error.message.contains('2') && error.message.contains('1'),
        "{error}"
    );
    assert_eq!(error.line, 1);
}

#[test]
fn v2_a_newer_schema_is_refused_even_with_keys_this_build_does_not_know() {
    let text = format!(
        "{}future_key = 1\n",
        HOST_HEAD.replace("schema = 1", "schema = 2")
    );
    let all = errors(&text);
    assert!(all.iter().any(|e| e.rule == "V2"), "{all:#?}");
    assert!(all.iter().all(|e| e.rule != "V1"), "{all:#?}");
}

#[test]
fn v3_a_listen_table_with_no_key_is_refused() {
    let text = "schema = 1\n[daemon]\nname = \"t\"\nkind = \"host\"\n[listen]\n";
    expect(text, "V3", "listen", "listen", 5, 2);
}

#[test]
fn v3_a_listen_table_with_two_keys_is_refused() {
    let text = CONTAINER_HEAD.replace("[auth]", "socket = \"auto\"\n[auth]");
    let error = expect(&text, "V3", "listen", "listen", 5, 2);
    assert_eq!(error.line, line_of(&text, "[listen]"));
}

#[test]
fn v3_tcp_without_a_client_token_file_is_refused() {
    let text = "schema = 1\n[daemon]\nname = \"t\"\nkind = \"container\"\n[listen]\ntcp = \"127.0.0.1:7000\"\n";
    let error = expect(text, "V3", "client_token_file", "listen.tcp", 6, 1);
    assert_eq!(error.line, line_of(text, "tcp"));
}

#[test]
fn v3_a_pod_with_no_listen_table_is_accepted() {
    // #1528: a pod's daemon is reached through the bridge its SSH server starts.
    let config = ok("schema = 1\n[daemon]\nname = \"t\"\nkind = \"kubernetes\"\n");
    assert!(config.listen.is_none());
}

#[test]
fn v4_a_relative_path_is_refused_with_its_key() {
    let text = host("[[github.tokens]]\nname = \"a\"\ntoken_file = \"secrets/a\"\n");
    let error = expect(
        &text,
        "V4",
        "token_file",
        "github.tokens[0].token_file",
        9,
        14,
    );
    assert_eq!(error.line, line_of(&text, "secrets/a"));
}

#[test]
fn v3_a_socket_is_refused_on_a_kubernetes_daemon_and_accepted_on_a_container() {
    let socket = |kind: &str| {
        CONTAINER_HEAD
            .replace("container", kind)
            .replace("tcp = \"127.0.0.1:7000\"", "socket = \"auto\"")
    };
    let error = expect(
        &socket("kubernetes"),
        "V3",
        "listen.socket",
        "listen.socket",
        6,
        1,
    );
    assert!(error.message.contains("uses `tcp`"), "{error}");
    ok(&socket("container"));
}

#[test]
fn v3_a_tcp_listener_is_refused_on_a_host_or_ssh_daemon() {
    for kind in ["host", "ssh"] {
        let text = format!(
            "schema = 1\n[daemon]\nname = \"t\"\nkind = \"{kind}\"\nhome = \"/h\"\n\
             [listen]\ntcp = \"127.0.0.1:7000\"\n[auth]\nclient_token_file = \"/run/t\"\n"
        );
        let error = expect(&text, "V3", "listen.tcp", "listen.tcp", 7, 1);
        assert!(error.message.contains("uses `socket`"), "{kind}: {error}");
    }
}

#[test]
fn v4_every_path_key_must_be_absolute() {
    // (body appended to a container file, the key V4 must name, its line:column)
    let cases: [(&str, &str, usize, usize); 9] = [
        (
            "[git]\nknown_hosts_file = \"rel/kh\"\n",
            "git.known_hosts_file",
            10,
            20,
        ),
        (
            "[git]\nconfig_file = \"rel/gc\"\n",
            "git.config_file",
            10,
            15,
        ),
        (
            "[git]\nssh_key_file = \"rel/k\"\nknown_hosts_file = \"/c/kh\"\n",
            "git.ssh_key_file",
            10,
            16,
        ),
        (
            "[git]\nsigning_key_file = \"rel/s\"\n",
            "git.signing_key_file",
            10,
            20,
        ),
        ("[ssh]\ndir = \"rel/ssh\"\n", "ssh.dir", 10, 7),
        (
            "[network]\nca_file = \"rel/ca\"\n",
            "network.ca_file",
            10,
            11,
        ),
        (
            "[startup]\nscript_file = \"rel/s.sh\"\n",
            "startup.script_file",
            10,
            15,
        ),
        (
            "[session.secret_env]\nNPM = \"rel/n\"\n",
            "session.secret_env.NPM",
            10,
            7,
        ),
        (
            "[[session.files]]\nfile = \"rel/f\"\nas = \".npmrc\"\n",
            "session.files[0].file",
            10,
            8,
        ),
    ];
    for (body, key, line, column) in cases {
        expect(&container(body), "V4", key, key, line, column);
    }
    let head = |daemon: &str, listen: &str| {
        format!("schema = 1\n[daemon]\nname = \"t\"\nkind = \"host\"\n{daemon}[listen]\n{listen}\n")
    };
    expect(
        &head("data_dir = \"rel\"\n", "socket = \"auto\""),
        "V4",
        "daemon.data_dir",
        "daemon.data_dir",
        5,
        12,
    );
    expect(
        &head("home = \"rel\"\n", "socket = \"auto\""),
        "V4",
        "daemon.home",
        "daemon.home",
        5,
        8,
    );
    expect(
        &head("", "socket = \"rel/s.sock\""),
        "V4",
        "listen.socket",
        "listen.socket",
        6,
        10,
    );
    expect(
        &container("[[projects]]\npath = \"rel/p\"\n"),
        "V4",
        "projects[0].path",
        "projects[0].path",
        10,
        8,
    );
}

#[test]
fn v4_a_tilde_is_not_expanded() {
    expect(
        &host("[storage]\nclone_root = \"~/src\"\n"),
        "V4",
        "clone_root",
        "storage.clone_root",
        8,
        14,
    );
}

#[test]
fn v4_windows_absolute_paths_are_accepted() {
    ok(&host("[storage]\nclone_root = 'C:\\Users\\me\\src'\n"));
}

#[test]
fn v5_duplicate_token_names_name_both_entries() {
    let entry = "[[github.tokens]]\nname = \"a\"\ntoken_file = \"/s/a\"\n";
    let text = host(&format!("{entry}{entry}"));
    let error = expect(&text, "V5", "a", "github.tokens[1].name", 11, 8);
    assert!(error.message.contains("line"), "{error}");
}

#[test]
fn v5_names_the_line_of_the_first_entry() {
    let entry =
        |name: &str| format!("[[github.tokens]]\nname = \"{name}\"\ntoken_file = \"/s/{name}\"\n");
    let text = host(&format!(
        "{}{}{}{}",
        entry("a"),
        entry("b"),
        entry("c"),
        entry("b")
    ));
    let error = expect(&text, "V5", "b", "github.tokens[3].name", 17, 8);
    let first_b = text
        .lines()
        .position(|l| l.contains("name = \"b\""))
        .unwrap()
        + 1;
    assert!(
        error.message.contains(&format!("line {}", first_b - 1)),
        "{error}"
    );
}

#[test]
fn v5_duplicate_cli_ids_and_project_paths_are_refused() {
    expect(
        &host("[[ai.cli]]\nid = \"pi\"\n[[ai.cli]]\nid = \"pi\"\n"),
        "V5",
        "pi",
        "ai.cli[1].id",
        10,
        6,
    );
    expect(
        &host("[[projects]]\npath = \"/p\"\n[[projects]]\npath = \"/p\"\n"),
        "V5",
        "/p",
        "projects[1].path",
        10,
        8,
    );
}

#[test]
fn v6_two_tokens_with_the_same_pattern_are_accepted() {
    let body = "[[github.tokens]]\nname = \"a\"\ntoken_file = \"/s/a\"\nrepos = [\"acme/*\"]\n\
        [[github.tokens]]\nname = \"b\"\ntoken_file = \"/s/b\"\nrepos = [\"acme/*\"]\n";
    assert_eq!(ok(&host(body)).github.tokens.len(), 2);
}

#[test]
fn v7_model_is_refused_for_a_cli_without_a_model_argument() {
    let text = host("[[ai.cli]]\nid = \"codex\"\nmodel = \"x\"\n");
    let error = expect(&text, "V7", "model", "ai.cli[0].model", 9, 9);
    assert_eq!(error.line, line_of(&text, "model"));
    assert!(error.message.contains("codex"), "{error}");
}

#[test]
fn v7_an_api_base_url_is_refused_for_a_cli_without_one() {
    expect(
        &host("[[ai.cli]]\nid = \"pi\"\napi_base_url = \"https://x\"\n"),
        "V7",
        "api_base_url",
        "ai.cli[0].api_base_url",
        9,
        16,
    );
    ok(&host(
        "[[ai.cli]]\nid = \"codex\"\napi_base_url = \"https://x\"\n",
    ));
}

#[test]
fn v7_a_sign_in_file_is_refused_for_copilot_and_pi() {
    for id in ["copilot", "pi"] {
        let body = format!("[[ai.cli]]\nid = \"{id}\"\nsign_in_file = \"/s/in\"\n");
        expect(
            &host(&body),
            "V7",
            "sign_in_file",
            "ai.cli[0].sign_in_file",
            9,
            16,
        );
    }
}

#[test]
fn v7_an_api_key_file_is_refused_for_a_cli_with_no_key_variable() {
    for id in ["copilot", "pi"] {
        let body = format!("[[ai.cli]]\nid = \"{id}\"\napi_key_file = \"/s/k\"\n");
        expect(
            &host(&body),
            "V7",
            "api_key_file",
            "ai.cli[0].api_key_file",
            9,
            16,
        );
    }
    ok(&host(
        "[[ai.cli]]\nid = \"codex\"\napi_key_file = \"/s/k\"\n",
    ));
}

#[test]
fn v7_a_version_must_look_like_a_version() {
    expect(
        &container("[[ai.cli]]\nid = \"pi\"\nversion = \"1.0; rm -rf\"\n"),
        "V7",
        "version",
        "ai.cli[0].version",
        11,
        11,
    );
    ok(&container(
        "[[ai.cli]]\nid = \"pi\"\nversion = \"1.2.3-beta.1\"\n",
    ));
}

#[test]
fn v7_a_version_on_a_host_daemon_is_a_warning() {
    let text = host("[[ai.cli]]\nid = \"pi\"\nversion = \"1.2.3\"\n");
    let (config, findings) = diagnose(&text, ORIGIN);
    assert!(config.is_some());
    assert!(findings
        .iter()
        .any(|f| f.severity == Severity::Warning && f.key.contains("version")));
}

#[test]
fn v8_daemon_owned_arguments_are_refused() {
    for arg in [
        "--resume",
        "--session-id=1",
        "--settings",
        "--mcp-config",
        "--input-format",
    ] {
        let body = format!("[[ai.cli]]\nid = \"claude_code\"\nargs = [\"{arg}\"]\n");
        let error = expect(
            &host(&body),
            "V8",
            arg.split('=').next().unwrap(),
            "ai.cli[0].args[0]",
            9,
            9,
        );
        assert!(error.message.contains(arg.split('=').next().unwrap()));
    }
    ok(&host(
        "[[ai.cli]]\nid = \"claude_code\"\nargs = [\"--permission-mode\", \"acceptEdits\"]\n",
    ));
}

#[test]
fn v9_more_than_one_credential_is_refused() {
    let body =
        "[[ai.cli]]\nid = \"claude_code\"\nsign_in_file = \"/s/a\"\napi_key_file = \"/s/b\"\n";
    expect(&host(body), "V9", "claude_code", "ai.cli[0]", 7, 1);
}

#[test]
fn v9_a_token_file_is_for_claude_code_and_copilot_only() {
    expect(
        &host("[[ai.cli]]\nid = \"codex\"\ntoken_file = \"/s/t\"\n"),
        "V9",
        "codex",
        "ai.cli[0].token_file",
        9,
        14,
    );
    ok(&host(
        "[[ai.cli]]\nid = \"copilot\"\ntoken_file = \"/s/t\"\n",
    ));
}

#[test]
fn v10_settings_file_and_place_are_refused_on_host_and_ssh() {
    expect(
        &host("[[ai.cli]]\nid = \"claude_code\"\nsettings_file = \"/c/s.json\"\n"),
        "V10",
        "settings_file",
        "ai.cli[0].settings_file",
        9,
        17,
    );
    let place = "[[ai.cli]]\nid = \"codex\"\nplace = [{ file = \"/c/a.md\", as = \"A.md\" }]\n";
    expect(&host(place), "V10", "place", "ai.cli[0].place", 9, 9);
    ok(&container(
        "[[ai.cli]]\nid = \"claude_code\"\nsettings_file = \"/c/s.json\"\n",
    ));
}

#[test]
fn v10_a_placed_file_may_not_escape_the_config_dir() {
    for escaping in ["../x", "/abs", "a/../../x"] {
        let body = format!(
            "[[ai.cli]]\nid = \"codex\"\nplace = [{{ file = \"/c/a.md\", as = \"{escaping}\" }}]\n"
        );
        expect(
            &container(&body),
            "V10",
            "place",
            "ai.cli[0].place[0].as",
            11,
            35,
        );
    }
}

#[test]
fn v12_a_remote_needs_a_clone_root_and_a_path_under_it() {
    expect(
        &host("[[projects]]\npath = \"/p\"\nremote = \"https://x/y\"\n"),
        "V12",
        "/p",
        "projects[0].path",
        8,
        8,
    );
    let outside = "[storage]\nclone_root = \"/src\"\n[[projects]]\npath = \"/other/p\"\nremote = \"https://x/y\"\n";
    expect(&host(outside), "V12", "/other/p", "projects[0].path", 10, 8);
    ok(&host("[storage]\nclone_root = \"/src\"\n[[projects]]\npath = \"/src/p\"\nremote = \"https://x/y\"\n"));
}

#[test]
fn v13_the_startup_timeout_is_one_to_3600() {
    for bad in ["0", "3601", "-5"] {
        let text = host(&format!(
            "[startup]\nscript_file = \"/s.sh\"\ntimeout_secs = {bad}\n"
        ));
        let error = expect(&text, "V13", "timeout_secs", "startup.timeout_secs", 9, 16);
        assert_eq!(error.line, line_of(&text, "timeout_secs"));
    }
    ok(&host(
        "[startup]\nscript_file = \"/s.sh\"\ntimeout_secs = 3600\n",
    ));
}

#[test]
fn v16_reserved_variable_names_are_refused_in_all_three_tables() {
    expect(
        &host("[session.env]\nPATH = \"/x\"\n"),
        "V16",
        "PATH",
        "session.env.PATH",
        8,
        8,
    );
    expect(
        &host("[session.env]\nGIT_CONFIG_COUNT = \"1\"\n"),
        "V16",
        "GIT_CONFIG_COUNT",
        "session.env.GIT_CONFIG_COUNT",
        8,
        20,
    );
    expect(
        &host("[session.secret_env]\nMICOLD_X = \"/s/x\"\n"),
        "V16",
        "MICOLD_X",
        "session.secret_env.MICOLD_X",
        8,
        12,
    );
    expect(
        &host("[[ai.cli]]\nid = \"codex\"\nenv = { CODEX_HOME = \"/x\" }\n"),
        "V16",
        "CODEX_HOME",
        "ai.cli[0].env.CODEX_HOME",
        9,
        22,
    );
    ok(&host("[session.env]\nRUST_LOG = \"info\"\n"));
}

/// #2175 T104a (FR-045): the daemon-wide allowlist refuses what a project's does.
#[test]
fn v16_a_reserved_or_malformed_name_is_refused_in_the_session_allowlist() {
    let text = host(
        "[session]\nenv_allowlist = [\"RUST_LOG\", \"GH_TOKEN\", \"GIT_ASKPASS\", \"1BAD\"]\n",
    );
    let all = errors(&text);
    for (index, name) in [(1, "GH_TOKEN"), (2, "GIT_ASKPASS"), (3, "1BAD")] {
        let key = format!("session.env_allowlist[{index}]");
        assert!(
            all.iter()
                .any(|e| e.rule == "V16" && e.key == key && e.message.contains(name)),
            "no V16 for {key} in {all:#?}"
        );
    }
    assert!(!all.iter().any(|e| e.key == "session.env_allowlist[0]"));
    let config = ok(&host("[session]\nenv_allowlist = [\"RUST_LOG\"]\n"));
    assert_eq!(config.session.env_allowlist, vec!["RUST_LOG".to_owned()]);
}

/// #2891: the worker auto-compact default is read, and a bad one is refused.
#[test]
fn v21_the_worker_auto_compact_default_is_validated() {
    use crate::sessions::auto_compact::AutoCompact;
    let none = ok(&host(""));
    assert_eq!(
        none.session.worker_auto_compact.setting(),
        Ok(AutoCompact::Default)
    );
    let on = ok(&host(
        "[session.worker_auto_compact]\nmode = \"on\"\nthreshold_pct = 70\n",
    ));
    assert_eq!(
        on.session.worker_auto_compact.setting(),
        Ok(AutoCompact::On {
            threshold_pct: Some(70)
        })
    );
    for bad in [
        "mode = \"on\"\nthreshold_pct = 99\n",
        "mode = \"off\"\nthreshold_pct = 50\n",
        "mode = \"maybe\"\n",
    ] {
        let all = errors(&host(&format!("[session.worker_auto_compact]\n{bad}")));
        assert!(
            all.iter()
                .any(|e| e.rule == "V21" && e.key == "session.worker_auto_compact"),
            "no V21 for {bad} in {all:#?}"
        );
    }
}

#[test]
fn v16_a_cli_key_variable_is_reserved_when_the_cli_has_a_key_file() {
    let body = "[[ai.cli]]\nid = \"claude_code\"\napi_key_file = \"/s/k\"\nenv = { ANTHROPIC_API_KEY = \"x\" }\n";
    expect(
        &host(body),
        "V16",
        "ANTHROPIC_API_KEY",
        "ai.cli[0].env.ANTHROPIC_API_KEY",
        10,
        29,
    );
    let session = "[[ai.cli]]\nid = \"copilot\"\ntoken_file = \"/s/k\"\n[session.env]\nCOPILOT_GITHUB_TOKEN = \"x\"\n";
    expect(
        &host(session),
        "V16",
        "COPILOT_GITHUB_TOKEN",
        "session.env.COPILOT_GITHUB_TOKEN",
        11,
        24,
    );
    ok(&host("[session.env]\nANTHROPIC_API_KEY = \"x\"\n"));
}

#[test]
fn v18_a_session_file_target_must_stay_inside_the_home() {
    for bad in ["/abs/.npmrc", "../x", "a/../../x"] {
        let body = format!("[[session.files]]\nfile = \"/s/n\"\nas = \"{bad}\"\n");
        expect(&host(&body), "V18", "as", "session.files[0].as", 9, 6);
    }
    ok(&host(
        "[[session.files]]\nfile = \"/s/n\"\nas = \".npmrc\"\nmode = \"0600\"\n",
    ));
}

#[test]
fn v18_a_session_file_may_not_target_a_cli_config_dir() {
    let body = "[[session.files]]\nfile = \"/s/n\"\nas = \".claude/settings.json\"\n";
    expect(&host(body), "V18", "as", "session.files[0].as", 9, 6);
}

#[test]
fn v18_two_session_files_may_not_collide() {
    let entry = "[[session.files]]\nfile = \"/s/n\"\nas = \".npmrc\"\n";
    expect(
        &host(&format!("{entry}{entry}")),
        "V18",
        ".npmrc",
        "session.files[1].as",
        12,
        6,
    );
}

#[test]
fn v18_equivalent_spellings_collide_and_claude_json_is_protected() {
    let a = "[[session.files]]\nfile = \"/s/n\"\nas = \"./.npmrc\"\n";
    let b = "[[session.files]]\nfile = \"/s/n\"\nas = \".NPMRC\"\n";
    expect(
        &host(&format!("{a}{b}")),
        "V18",
        "collides",
        "session.files[1].as",
        12,
        6,
    );
    expect(
        &host("[[session.files]]\nfile = \"/s/n\"\nas = \".claude.json\"\n"),
        "V18",
        "as",
        "session.files[0].as",
        9,
        6,
    );
}

#[test]
fn v8_the_finding_points_at_the_offending_element() {
    let text =
        host("[[ai.cli]]\nid = \"claude_code\"\nargs = [\n  \"--ok\",\n  \"--settings\",\n]\n");
    let error = expect(&text, "V8", "--settings", "ai.cli[0].args[1]", 11, 3);
    assert_eq!(error.line, line_of(&text, "--settings"));
}

#[test]
fn idle_stop_accepts_default_off_and_seconds_and_names_a_bad_value() {
    let kind = |value: &str| {
        HOST_HEAD.replace(
            "name = \"t\"",
            &format!("name = \"t\"\nidle_stop = {value}"),
        )
    };
    assert_eq!(
        ok(&kind("\"off\"")).daemon.idle_stop,
        Some(IdleStopSetting::Off)
    );
    assert_eq!(
        ok(&kind("90")).daemon.idle_stop,
        Some(IdleStopSetting::Secs(90))
    );
    for (bad, message) in [
        ("-5", "invalid `idle_stop` -5 (expected"),
        ("0", "invalid `idle_stop` 0 (expected"),
        ("\"soon\"", "invalid `idle_stop` \"soon\" (expected"),
        (
            "true",
            "invalid type: boolean `true`, expected \"default\", \"off\"",
        ),
    ] {
        let error = errors(&kind(bad)).remove(0);
        assert_eq!(error.rule, "type", "{bad}: {error}");
        assert_eq!((error.line, error.column), (4, 13), "{bad}: {error}");
        assert!(error.message.contains(message), "{bad}: {error}");
    }
}

#[test]
fn v18_a_session_file_mode_is_octal() {
    let body = "[[session.files]]\nfile = \"/s/n\"\nas = \".npmrc\"\nmode = \"rw\"\n";
    expect(&host(body), "V18", "mode", "session.files[0].mode", 10, 8);
}

#[test]
fn v18_an_ssh_key_needs_known_hosts() {
    let text = container("[git]\nssh_key_file = \"/s/k\"\n");
    let error = expect(&text, "V18", "known_hosts_file", "git.ssh_key_file", 10, 1);
    assert_eq!(error.line, line_of(&text, "ssh_key_file"));
    ok(&container(
        "[git]\nssh_key_file = \"/s/k\"\nknown_hosts_file = \"/c/kh\"\n",
    ));
}

#[test]
fn v19_machine_sign_in_is_for_host_and_ssh_only() {
    let body = "[[ai.cli]]\nid = \"claude_code\"\nuse_machine_sign_in = true\n";
    expect(
        &container(body),
        "V19",
        "claude_code",
        "ai.cli[0].use_machine_sign_in",
        11,
        23,
    );
    ok(&host(body));
}

#[test]
fn v19_machine_sign_in_excludes_every_other_credential() {
    for other in ["sign_in_file", "token_file", "api_key_file"] {
        let body = format!(
            "[[ai.cli]]\nid = \"claude_code\"\nuse_machine_sign_in = true\n{other} = \"/s/x\"\n"
        );
        expect(
            &host(&body),
            "V19",
            "claude_code",
            "ai.cli[0].use_machine_sign_in",
            9,
            23,
        );
    }
}

#[test]
fn several_semantic_errors_are_all_reported() {
    let body = "[session.env]\nPATH = \"/x\"\n[[projects]]\npath = \"rel\"\n";
    let all = errors(&host(body));
    let found: Vec<(&str, &str)> = all.iter().map(|e| (e.rule, e.key.as_str())).collect();
    assert_eq!(
        found,
        [("V4", "projects[0].path"), ("V16", "session.env.PATH")],
        "{all:#?}"
    );
}

#[test]
fn a_syntax_error_is_reported_with_its_position() {
    let all = errors("schema = 1\n[daemon\n");
    assert_eq!(all[0].line, 2);
}

// --- check_files: V14, V15, V17 ---

#[cfg(unix)]
fn secret_file(dir: &std::path::Path, name: &str, mode: u32) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let file = dir.join(name);
    std::fs::write(&file, "s3cr3t-value\n").unwrap();
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(mode)).unwrap();
    file
}

#[cfg(unix)]
#[test]
fn v14_a_wide_secret_is_a_warning_on_host_and_an_error_in_a_container() {
    let dir = tempfile::tempdir().unwrap();
    let file = secret_file(dir.path(), "tok", 0o644);
    let body = format!(
        "[[github.tokens]]\nname = \"a\"\ntoken_file = \"{}\"\n",
        file.display()
    );
    for (text, severity) in [
        (host(&body), Severity::Warning),
        (container(&body), Severity::Error),
    ] {
        let found = check_files(&text, ORIGIN, &ok(&text));
        let finding = found
            .iter()
            .find(|f| f.rule == "V14" && f.key.contains("token_file"))
            .unwrap();
        assert_eq!(finding.severity, severity);
        assert_eq!(finding.key, "github.tokens[0].token_file");
        assert_eq!(finding.line, line_of(&text, &file.display().to_string()));
        assert_eq!(finding.column, 14, "V14 points at the path value");
    }
}

/// A pod's Secret mounts are `root:<fsGroup>` mode 0440 (the manifest's `defaultMode`), so the
/// daemon's group reads them: V14 must not refuse that, only a file others can read.
#[cfg(unix)]
#[test]
fn v14_a_group_readable_secret_passes_in_a_pod_only() {
    let dir = tempfile::tempdir().unwrap();
    let body = |file: &std::path::Path| {
        format!(
            "[[github.tokens]]\nname = \"a\"\ntoken_file = \"{}\"\n",
            file.display()
        )
    };
    let group = secret_file(dir.path(), "group", 0o440);
    let other = secret_file(dir.path(), "other", 0o644);
    let v14 = |text: &str| {
        check_files(text, ORIGIN, &ok(text))
            .into_iter()
            .any(|f| f.rule == "V14" && f.severity == Severity::Error)
    };
    let pod =
        |file: &std::path::Path| KUBERNETES.replace("[auth]", &format!("{}\n[auth]", body(file)));
    assert!(!v14(&pod(&group)), "a pod's 0440 token is accepted");
    assert!(v14(&pod(&other)), "a pod's world-readable token is refused");
    assert!(
        v14(&container(&body(&group))),
        "a container still needs 0600"
    );
}

#[cfg(unix)]
#[test]
fn v14_an_owner_only_secret_passes() {
    let dir = tempfile::tempdir().unwrap();
    let file = secret_file(dir.path(), "tok", 0o600);
    let body = format!(
        "[[github.tokens]]\nname = \"a\"\ntoken_file = \"{}\"\n",
        file.display()
    );
    let text = container(&body);
    assert!(check_files(&text, ORIGIN, &ok(&text))
        .iter()
        .all(|f| f.rule != "V14"));
}

#[test]
fn v15_a_missing_required_file_is_an_error_naming_the_path() {
    let body = "[startup]\nscript_file = \"/nonexistent/start.sh\"\n";
    let text = host(body);
    let found = check_files(&text, ORIGIN, &ok(&text));
    let finding = found.iter().find(|f| f.rule == "V15").unwrap();
    assert!(finding.message.contains("/nonexistent/start.sh"));
    assert_eq!(finding.key, "startup.script_file");
    assert_eq!(finding.line, line_of(&text, "script_file"));
    assert_eq!(finding.column, 15, "V15 points at the path value");
}

#[test]
fn v15_a_missing_secret_is_not_a_start_refusal() {
    let text = host("[[github.tokens]]\nname = \"a\"\ntoken_file = \"/nonexistent/a\"\n");
    assert!(check_files(&text, ORIGIN, &ok(&text))
        .iter()
        .all(|f| f.rule != "V15"));
}

#[test]
fn v17_a_placed_mcp_config_that_defines_micold_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("mcp.json");
    std::fs::write(&file, r#"{"mcpServers":{"micold":{"command":"x"}}}"#).unwrap();
    let body = format!(
        "[[ai.cli]]\nid = \"claude_code\"\nplace = [{{ file = '{}', as = \".mcp.json\" }}]\n",
        file.display()
    );
    let text = container(&body);
    let found = check_files(&text, ORIGIN, &ok(&text));
    let finding = found.iter().find(|f| f.rule == "V17").unwrap();
    assert!(finding.message.contains("micold"));
    assert_eq!(finding.key, "ai.cli[0].place[0].file");
    assert_eq!(finding.line, line_of(&text, "place"));
    assert_eq!(finding.column, 19, "V17 points at the file value");
}

#[test]
fn v17_a_placed_file_without_that_server_passes() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("mcp.json");
    std::fs::write(&file, r#"{"mcpServers":{"other":{}}}"#).unwrap();
    let body = format!(
        "[[ai.cli]]\nid = \"claude_code\"\nplace = [{{ file = '{}', as = \".mcp.json\" }}]\n",
        file.display()
    );
    let text = container(&body);
    assert!(check_files(&text, ORIGIN, &ok(&text))
        .iter()
        .all(|f| f.rule != "V17"));
}

// --- T008: SC-005 ---

#[test]
fn debug_and_display_never_contain_a_secrets_content() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("tok");
    std::fs::write(&file, "s3cr3t-value\n").unwrap();
    let body = format!(
        "[[github.tokens]]\nname = \"a\"\ntoken_file = '{0}'\n[session.secret_env]\nNPM = '{0}'\n",
        file.display()
    );
    let config = ok(&host(&body));
    let secret = &config.github.tokens[0].token_file;
    let value = secret.read().unwrap();
    assert_eq!(value.expose(), "s3cr3t-value");
    let shown = format!(
        "{config:?}{config:#?}{secret:?}{secret}{value:?}{:?}{}",
        resolved_view(&config),
        resolved_view(&config)
    );
    assert!(!shown.contains("s3cr3t-value"), "{shown}");
    assert!(shown.contains(&file.display().to_string()));
}

#[test]
fn a_secret_path_prints_its_path() {
    let secret = SecretPath::new("/run/secrets/x");
    assert!(format!("{secret:?}").contains("/run/secrets/x"));
    assert_eq!(secret.to_string(), "/run/secrets/x");
}

// --- #1728: [orchestrator] ---

const ORCH_PAIR: &str = "[orchestrator]\nurl = \"https://orch.example:8443\"\n\
    ca_file = \"/s/ca.pem\"\ncert_file = \"/s/c.pem\"\nkey_file = \"/s/k.pem\"\n";

#[test]
fn orchestrator_a_complete_table_parses_and_the_view_shows_paths_and_states() {
    let config = ok(&host(ORCH_PAIR));
    let o = config.orchestrator.as_ref().unwrap();
    assert_eq!(o.url.as_deref(), Some("https://orch.example:8443"));
    let text = resolved_view(&config).to_string();
    assert!(
        text.contains("orchestrator.url: https://orch.example:8443"),
        "{text}"
    );
    for (key, path) in [
        ("ca_file", "/s/ca.pem"),
        ("cert_file", "/s/c.pem"),
        ("key_file", "/s/k.pem"),
    ] {
        assert!(
            text.contains(&format!("orchestrator.{key}: {path} (missing)")),
            "{key}: {text}"
        );
    }
    let token = host("[orchestrator]\nurl = \"https://o\"\nenrollment_token_file = \"/s/t\"\n");
    let text = resolved_view(&ok(&token)).to_string();
    assert!(
        text.contains("orchestrator.enrollment_token_file: /s/t (missing)"),
        "{text}"
    );
}

#[test]
fn orchestrator_an_unknown_key_is_refused_with_its_position() {
    let text = host(&format!("{ORCH_PAIR}bogus = 1\n"));
    let error = expect(&text, "V1", "bogus", "bogus", 12, 1);
    assert!(error.message.contains("[orchestrator]"), "{error}");
}

#[test]
fn orchestrator_no_table_changes_nothing() {
    for text in [HOST, SSH, CONTAINER, KUBERNETES] {
        let config = ok(text);
        assert!(config.orchestrator.is_none());
        let view = resolved_view(&config);
        assert!(view.orchestrator.is_none());
        assert!(!view.to_string().contains("orchestrator"));
    }
}

#[cfg(unix)]
#[test]
fn orchestrator_the_view_shows_a_readable_file_with_its_mode_and_never_content() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let mut text = String::new();
    for keys in [
        &["ca_file", "cert_file", "key_file"][..],
        &["enrollment_token_file"][..],
    ] {
        let mut body = String::from("[orchestrator]\nurl = \"https://o\"\n");
        for key in keys {
            let file = dir.path().join(key);
            std::fs::write(&file, "s3cr3t-sentinel\n").unwrap();
            std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o600)).unwrap();
            body.push_str(&format!("{key} = \"{}\"\n", file.display()));
        }
        let config = ok(&host(&body));
        assert!(!format!("{config:?}").contains("s3cr3t-sentinel"));
        text.push_str(&resolved_view(&config).to_string());
    }
    for key in ["ca_file", "cert_file", "key_file", "enrollment_token_file"] {
        let path = dir.path().join(key);
        assert!(
            text.contains(&format!(
                "orchestrator.{key}: {} (readable, 0600)",
                path.display()
            )),
            "{text}"
        );
    }
    assert!(!text.contains("s3cr3t-sentinel"));
}

#[test]
fn orchestrator_the_view_shows_a_missing_file_for_all_four_keys() {
    let pair = "[orchestrator]\nurl = \"https://o\"\nca_file = \"/nonexistent/ca\"\n\
        cert_file = \"/nonexistent/c\"\nkey_file = \"/nonexistent/k\"\n";
    let token = "[orchestrator]\nurl = \"https://o\"\nenrollment_token_file = \"/nonexistent/t\"\n";
    for (body, path) in [(pair, "ca"), (pair, "c"), (pair, "k"), (token, "t")] {
        let text = resolved_view(&ok(&host(body))).to_string();
        assert!(
            text.contains(&format!("/nonexistent/{path} (missing)")),
            "{text}"
        );
    }
}

#[test]
fn o1_a_missing_url_is_reported_at_the_header() {
    let text = host("[orchestrator]\nenrollment_token_file = \"/s/t\"\n");
    expect(&text, "O1", "url", "orchestrator", 7, 1);
}

#[test]
fn o2_a_url_that_is_not_https_is_reported_at_its_value() {
    let text = host("[orchestrator]\nurl = \"http://o\"\nenrollment_token_file = \"/s/t\"\n");
    let error = expect(&text, "O2", "https", "orchestrator.url", 8, 7);
    assert!(error.message.contains("https"), "{error}");
    let text = host("[orchestrator]\nurl = \"not a url\"\nenrollment_token_file = \"/s/t\"\n");
    expect(&text, "O2", "valid URL", "orchestrator.url", 8, 7);
    let text = host("[orchestrator]\nurl = \"https://\"\nenrollment_token_file = \"/s/t\"\n");
    expect(&text, "O2", "valid URL", "orchestrator.url", 8, 7);
}

#[test]
fn o2_a_url_with_credentials_a_fragment_or_no_host_is_reported_at_its_value() {
    for url in [
        "https://u:p@h",
        "https://u@h",
        "https://h/#f",
        "https://h#f",
        "https://:8443",
        "",
    ] {
        let text = host(&format!(
            "[orchestrator]\nurl = \"{url}\"\nenrollment_token_file = \"/s/t\"\n"
        ));
        let error = expect(&text, "O2", "valid URL", "orchestrator.url", 8, 7);
        assert!(!error.message.contains('@'), "{error}");
    }
    ok(&host(
        "[orchestrator]\nurl = \"https://h:8443/p?q=1\"\nenrollment_token_file = \"/s/t\"\n",
    ));
}

#[test]
fn orchestrator_a_second_table_is_refused() {
    let text = host(&format!("{ORCH_PAIR}[orchestrator]\nurl = \"https://o\"\n"));
    let all = errors(&text);
    assert!(
        all.iter().any(|e| e.message.contains("duplicate")),
        "{all:#?}"
    );
}

#[test]
fn o3_a_certificate_without_a_key_and_the_reverse_name_the_present_key() {
    let text = host("[orchestrator]\nurl = \"https://o\"\ncert_file = \"/s/c\"\n");
    let error = expect(&text, "O3", "key_file", "orchestrator.cert_file", 9, 1);
    assert!(error.message.contains("requires"), "{error}");
    let text = host("[orchestrator]\nurl = \"https://o\"\nkey_file = \"/s/k\"\n");
    expect(&text, "O3", "cert_file", "orchestrator.key_file", 9, 1);
}

// --- #1729 (FR-018): the CA pin and the enrollment URL ---

const PIN: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

#[test]
fn the_ca_pin_and_enroll_url_parse_and_show_in_the_view() {
    let text = host(&format!(
        "{ORCH_PAIR}ca_sha256 = \"{PIN}\"\nenroll_url = \"https://orch.example:8444/v1/enroll\"\n"
    ));
    let config = ok(&text);
    let o = config.orchestrator.as_ref().unwrap();
    assert_eq!(o.ca_sha256.as_deref(), Some(PIN));
    let view = resolved_view(&config).to_string();
    assert!(
        view.contains(&format!("orchestrator.ca_sha256: {PIN}")),
        "{view}"
    );
    assert!(
        view.contains("orchestrator.enroll_url: https://orch.example:8444/v1/enroll"),
        "{view}"
    );
}

#[test]
fn a_malformed_ca_pin_or_a_plain_http_enroll_url_is_refused() {
    let text = host(&format!("{ORCH_PAIR}ca_sha256 = \"ABC\"\n"));
    expect(&text, "O6", "ca_sha256", "orchestrator.ca_sha256", 12, 13);
    let text = host(&format!(
        "{ORCH_PAIR}enroll_url = \"http://orch.example/v1/enroll\"\n"
    ));
    expect(&text, "O2", "enroll_url", "orchestrator.enroll_url", 12, 14);
}

#[test]
fn o4_a_token_and_a_certificate_pair_are_reported_at_the_token_key() {
    let text = host(&format!("{ORCH_PAIR}enrollment_token_file = \"/s/t\"\n"));
    let error = expect(
        &text,
        "O4",
        "not both",
        "orchestrator.enrollment_token_file",
        12,
        1,
    );
    assert!(error.message.contains("remove one"), "{error}");
}

#[test]
fn o4_a_token_and_a_key_without_a_certificate_are_reported_at_the_token_key() {
    let text = host(
        "[orchestrator]\nurl = \"https://o\"\nkey_file = \"/s/k\"\nenrollment_token_file = \"/s/t\"\n",
    );
    expect(
        &text,
        "O4",
        "not both",
        "orchestrator.enrollment_token_file",
        10,
        1,
    );
}

#[test]
fn o4_a_token_and_a_certificate_without_a_key_are_reported_at_the_token_key() {
    let text = host(
        "[orchestrator]\nurl = \"https://o\"\ncert_file = \"/s/c\"\nenrollment_token_file = \"/s/t\"\n",
    );
    expect(
        &text,
        "O4",
        "not both",
        "orchestrator.enrollment_token_file",
        10,
        1,
    );
}

#[test]
fn o5_neither_a_token_nor_a_pair_is_reported_at_the_header() {
    let text = host("[orchestrator]\nurl = \"https://o\"\n");
    let error = expect(&text, "O5", "enrollment_token_file", "orchestrator", 7, 1);
    assert!(error.message.contains("add one"), "{error}");
}

#[test]
fn an_empty_orchestrator_table_reports_the_url_and_the_choice_at_the_header() {
    let text = host("[orchestrator]\n");
    let all = errors(&text);
    assert_eq!(all.len(), 2, "{all:#?}");
    assert!(all
        .iter()
        .any(|e| e.rule == "O1" && (e.line, e.column) == (7, 1)));
    assert!(all
        .iter()
        .any(|e| e.rule == "O5" && (e.line, e.column) == (7, 1)));
}

#[test]
fn the_header_position_is_the_opening_bracket_with_keys_below() {
    let text = host("\n  [orchestrator]\nenrollment_token_file = \"/s/t\"\n");
    expect(&text, "O1", "url", "orchestrator", 8, 3);
}

#[test]
fn v4_a_relative_or_empty_orchestrator_path_is_reported_at_its_value() {
    for key in ["ca_file", "enrollment_token_file"] {
        let other = if key == "ca_file" {
            "enrollment_token_file = \"/s/t\"\n"
        } else {
            ""
        };
        let text = host(&format!(
            "[orchestrator]\nurl = \"https://o\"\n{other}{key} = \"rel/x\"\n"
        ));
        let line = line_of(&text, "rel/x");
        let error = errors(&text)
            .into_iter()
            .find(|e| e.rule == "V4" && e.key == format!("orchestrator.{key}"))
            .unwrap_or_else(|| panic!("no V4 for {key}"));
        assert_eq!((error.line, error.column), (line, key.len() + 4), "{error}");
    }
    let text = host("[orchestrator]\nurl = \"https://o\"\nkey_file = \"\"\ncert_file = \"/s/c\"\n");
    expect(&text, "V4", "key_file", "orchestrator.key_file", 9, 12);
}

#[test]
fn a_wrong_value_type_in_the_orchestrator_table_is_reported_at_the_value() {
    let text = host("[orchestrator]\nurl = 5\n");
    let error = expect(&text, "type", "", "", 8, 7);
    assert!(error.to_string().starts_with("daemon.toml:8:7:"), "{error}");
}

#[test]
fn daemon_id_defaults_to_local_reads_a_valid_id_and_names_a_bad_one() {
    assert_eq!(ok(HOST_HEAD).wire_id().as_str(), "local");
    let with_id =
        |value: &str| HOST_HEAD.replace("name = \"t\"", &format!("name = \"t\"\nid = \"{value}\""));
    assert_eq!(ok(&with_id("dev-box")).wire_id().as_str(), "dev-box");
    let error = errors(&with_id("Bad Id")).remove(0);
    assert!(error.message.contains("daemon id"), "{error}");
    assert!(error.to_string().contains("id"), "{error}");
}

#[cfg(unix)]
fn orch_files(dir: &std::path::Path, mode: u32) -> String {
    let mut body = String::from("[orchestrator]\nurl = \"https://o\"\n");
    for key in ["ca_file", "cert_file", "key_file"] {
        let file = secret_file(dir, key, mode);
        body.push_str(&format!("{key} = \"{}\"\n", file.display()));
    }
    body
}

#[cfg(unix)]
#[test]
fn orchestrator_no_secret_content_reaches_debug_display_or_the_view() {
    let dir = tempfile::tempdir().unwrap();
    let body = orch_files(dir.path(), 0o600);
    let token = secret_file(dir.path(), "token", 0o600);
    let texts = [
        host(&body),
        host(&format!(
            "[orchestrator]\nurl = \"https://o\"\nenrollment_token_file = \"{}\"\n",
            token.display()
        )),
    ];
    for text in texts {
        let config = ok(&text);
        let view = resolved_view(&config);
        let mut shown = format!("{config:?}\n{view:?}\n{view}\n");
        let o = config.orchestrator.as_ref().unwrap();
        for secret in [
            &o.ca_file,
            &o.cert_file,
            &o.key_file,
            &o.enrollment_token_file,
        ]
        .into_iter()
        .flatten()
        {
            shown.push_str(&format!("{secret:?} {secret}\n"));
        }
        for finding in check_files(&text, ORIGIN, &config) {
            shown.push_str(&format!("{finding}\n"));
        }
        assert!(!shown.contains("s3cr3t-value"), "{shown}");
        assert!(shown.contains("(readable, 0600)"), "{shown}");
    }
}

#[test]
fn orchestrator_files_v15_a_missing_file_is_an_error_for_all_four_keys() {
    let pair = "[orchestrator]\nurl = \"https://o\"\nca_file = \"/nonexistent/ca\"\n\
        cert_file = \"/nonexistent/c\"\nkey_file = \"/nonexistent/k\"\n";
    let token = "[orchestrator]\nurl = \"https://o\"\nenrollment_token_file = \"/nonexistent/t\"\n";
    for (body, keys) in [
        (pair, &["ca_file", "cert_file", "key_file"][..]),
        (token, &["enrollment_token_file"][..]),
    ] {
        let text = host(body);
        let found = check_files(&text, ORIGIN, &ok(&text));
        for key in keys {
            let key = format!("orchestrator.{key}");
            let f = found
                .iter()
                .find(|f| f.rule == "V15" && f.key == key)
                .unwrap_or_else(|| panic!("no V15 for {key}: {found:#?}"));
            assert_eq!(f.severity, Severity::Error);
            assert_eq!(f.line, line_of(&text, key.rsplit('.').next().unwrap()));
        }
    }
}

#[cfg(unix)]
#[test]
fn orchestrator_files_v15_a_directory_is_not_a_regular_file() {
    let dir = tempfile::tempdir().unwrap();
    let text = host(&format!(
        "[orchestrator]\nurl = \"https://o\"\nenrollment_token_file = \"{}\"\n",
        dir.path().display()
    ));
    let found = check_files(&text, ORIGIN, &ok(&text));
    assert!(
        found
            .iter()
            .any(|f| f.rule == "V15" && f.key == "orchestrator.enrollment_token_file"),
        "{found:#?}"
    );
}

#[cfg(unix)]
#[test]
fn orchestrator_files_v14_key_and_token_modes_warn_on_host_and_fail_in_a_container() {
    let dir = tempfile::tempdir().unwrap();
    let pair = orch_files(dir.path(), 0o644);
    let token_file = secret_file(dir.path(), "token", 0o644);
    let token = format!(
        "[orchestrator]\nurl = \"https://o\"\nenrollment_token_file = \"{}\"\n",
        token_file.display()
    );
    for (body, key) in [
        (&pair, "orchestrator.key_file"),
        (&token, "orchestrator.enrollment_token_file"),
    ] {
        for (text, severity) in [
            (host(body), Severity::Warning),
            (container(body), Severity::Error),
        ] {
            let found = check_files(&text, ORIGIN, &ok(&text));
            let f = found
                .iter()
                .find(|f| f.rule == "V14" && f.key == key)
                .unwrap_or_else(|| panic!("no V14 for {key}: {found:#?}"));
            assert_eq!(f.severity, severity);
        }
    }
    // The CA and the certificate are public: no V14 for them.
    let text = host(&pair);
    assert!(check_files(&text, ORIGIN, &ok(&text))
        .iter()
        .all(|f| f.rule != "V14" || f.key == "orchestrator.key_file"));
}

#[cfg(unix)]
#[test]
fn orchestrator_files_owner_only_files_pass() {
    let dir = tempfile::tempdir().unwrap();
    let text = host(&orch_files(dir.path(), 0o600));
    assert!(check_files(&text, ORIGIN, &ok(&text)).is_empty());
}

#[test]
fn kind_serializes_as_the_word_it_parses_from() {
    for kind in [Kind::Host, Kind::Ssh, Kind::Container, Kind::Kubernetes] {
        let json = serde_json::to_string(&kind).unwrap();
        assert_eq!(json, format!("\"{}\"", kind.as_str()));
        assert_eq!(serde_json::from_str::<Kind>(&json).unwrap(), kind);
    }
}

// --- #1725: [orchestrator_link] ---

#[test]
fn orchestrator_link_defaults_to_off_with_no_socket() {
    for text in [HOST, SSH, CONTAINER, KUBERNETES] {
        assert!(ok(text).orchestrator_link.is_none());
    }
    let link = ok(&host("[orchestrator_link]\n"))
        .orchestrator_link
        .unwrap();
    assert!(!link.enabled);
    assert_eq!(link.socket, None);
}

#[test]
fn orchestrator_link_reads_enabled_and_socket() {
    let text = host("[orchestrator_link]\nenabled = true\nsocket = \"/run/o.sock\"\n");
    let link = ok(&text).orchestrator_link.unwrap();
    assert!(link.enabled);
    assert_eq!(link.socket, Some(PathBuf::from("/run/o.sock")));
}

#[test]
fn orchestrator_link_an_unknown_key_is_refused_with_its_position() {
    let text = host("[orchestrator_link]\nenabled = true\nbogus = 1\n");
    let error = expect(&text, "V1", "bogus", "bogus", 9, 1);
    assert!(error.message.contains("[orchestrator_link]"), "{error}");
}

#[test]
fn orchestrator_link_a_wrong_type_is_refused() {
    for body in [
        "[orchestrator_link]\nenabled = \"yes\"\n",
        "[orchestrator_link]\nsocket = 3\n",
    ] {
        assert!(!errors(&host(body)).is_empty(), "{body}");
    }
}

#[test]
fn orchestrator_link_l1_an_empty_socket_is_refused_at_the_key() {
    let text = host("[orchestrator_link]\nenabled = true\nsocket = \"\"\n");
    expect(&text, "L1", "empty", "orchestrator_link.socket", 9, 10);
}

#[test]
fn orchestrator_link_is_independent_of_the_orchestrator_rules() {
    // A valid link beside an invalid `[orchestrator]` reports O-rules only; a valid
    // `[orchestrator]` beside a bad link reports L1 only.
    let bad_orch =
        host("[orchestrator_link]\nsocket = \"/run/o.sock\"\n[orchestrator]\nurl = \"http://o\"\n");
    let orch_errors = errors(&bad_orch);
    assert!(!orch_errors.is_empty() && orch_errors.iter().all(|e| e.rule.starts_with('O')));
    let bad_link = host(&format!("{ORCH_PAIR}[orchestrator_link]\nsocket = \"\"\n"));
    let link_errors = errors(&bad_link);
    assert!(!link_errors.is_empty() && link_errors.iter().all(|e| e.rule == "L1"));
}

#[test]
fn orchestrator_link_l2_both_carriers_are_refused_naming_both_tables() {
    let text = host(&format!("{ORCH_PAIR}[orchestrator_link]\nenabled = true\n"));
    let found = errors(&text);
    let l2: Vec<_> = found.iter().filter(|e| e.rule == "L2").collect();
    assert_eq!(l2.len(), 1, "{found:?}");
    assert!(l2[0].message.contains("[orchestrator]"), "{}", l2[0]);
    assert!(l2[0].message.contains("[orchestrator_link]"), "{}", l2[0]);
    // A disabled link table beside `[orchestrator]` is one carrier.
    let off = host(&format!(
        "{ORCH_PAIR}[orchestrator_link]\nenabled = false\n"
    ));
    ok(&off);
}

#[test]
fn link_listener_l3_the_files_are_required_and_listen_is_an_address() {
    let full = "[link_listener]\nlisten = \"0.0.0.0:8443\"\ncert_file = \"/s/c\"\n\
                key_file = \"/s/k\"\nclient_ca_file = \"/s/ca\"\n";
    let config = ok(&host(full));
    let listener = config.link_listener.unwrap();
    assert_eq!(listener.listen.as_deref(), Some("0.0.0.0:8443"));
    let found = errors(&host("[link_listener]\nlisten = \"0.0.0.0:8443\"\n"));
    let l3: Vec<_> = found.iter().filter(|e| e.rule == "L3").collect();
    assert_eq!(l3.len(), 3, "{found:?}");
    // `listen` may come from `--link-listen` instead.
    let no_listen = full.replace("listen = \"0.0.0.0:8443\"\n", "");
    assert_eq!(ok(&host(&no_listen)).link_listener.unwrap().listen, None);
    assert!(l3.iter().any(|e| e.message.contains("client_ca_file")));
    let bad = full.replace("0.0.0.0:8443", "nowhere");
    assert!(errors(&host(&bad))
        .iter()
        .any(|e| e.rule == "L3" && e.message.contains("nowhere")));
    assert_eq!(ok(&host("")).link_listener, None);
}

#[test]
fn provisioning_table_parses_with_defaults_and_rejects_unknown_keys() {
    assert_eq!(ok(&host("")).provisioning, None);
    let full = ok(&host(
        "[provisioning]\nadvertise_url = \"https://o.example\"\npod_namespace = \"sessions\"\n\
         pod_image = \"registry.example/daemon:1\"\nenabled = false\n",
    ));
    let table = full.provisioning.unwrap();
    assert_eq!(table.advertise_url.as_deref(), Some("https://o.example"));
    assert_eq!(table.pod_namespace.as_deref(), Some("sessions"));
    assert_eq!(
        table.pod_image.as_deref(),
        Some("registry.example/daemon:1")
    );
    assert!(!table.enabled);
    let bare = ok(&host("[provisioning]\n")).provisioning.unwrap();
    assert!(bare.enabled);
    assert_eq!(bare.pod_image, None);
    assert!(parse(&host("[provisioning]\nbogus = 1\n"), ORIGIN).is_err());
}

// --- #1948: [database] ---

fn database_files_in(dir: &std::path::Path, url: Option<&str>) -> String {
    let file = dir.join("url");
    if let Some(url) = url {
        std::fs::write(&file, url).unwrap();
        std::fs::set_permissions(&file, std::os::unix::fs::PermissionsExt::from_mode(0o600))
            .unwrap();
    }
    format!("[database]\nurl_file = \"{}\"\n", file.display())
}

fn file_findings(body: &str) -> Vec<ConfigError> {
    let text = host(body);
    check_files(&text, ORIGIN, &ok(&text))
}

#[test]
fn database_parses_with_defaults_and_rejects_an_unknown_key() {
    let config = ok(&host(
        "[database]\nurl_file = \"/s/u\"\nca_file = \"/s/ca\"\npool_size = 9\n",
    ));
    let d = config.database.as_ref().unwrap();
    assert_eq!(d.url_file.as_ref().unwrap().path(), PathBuf::from("/s/u"));
    assert_eq!(d.pool_size, 9);
    assert_eq!(
        ok(&host("[database]\nurl_file = \"/s/u\"\n"))
            .database
            .unwrap()
            .pool_size,
        5
    );
    assert!(ok(&host("")).database.is_none());
    let error = parse(
        &host("[database]\nurl_file = \"/s/u\"\nhost = \"h\"\n"),
        ORIGIN,
    )
    .unwrap_err();
    assert!(error[0].message.contains("host"), "{error:?}");
}

#[test]
fn database_pool_size_outside_one_to_sixty_four_names_the_key() {
    for size in [0, 65] {
        let text = host(&format!(
            "[database]\nurl_file = \"/s/u\"\npool_size = {size}\n"
        ));
        expect(&text, "D2", "pool_size", "database.pool_size", 9, 13);
    }
    for size in [1, 64] {
        ok(&host(&format!(
            "[database]\nurl_file = \"/s/u\"\npool_size = {size}\n"
        )));
    }
}

#[test]
fn database_without_url_file_names_the_key() {
    expect(
        &host("[database]\npool_size = 3\n"),
        "D1",
        "database.url_file",
        "database",
        7,
        1,
    );
}

#[test]
fn database_a_relative_url_file_is_refused() {
    expect(
        &host("[database]\nurl_file = \"rel/u\"\n"),
        "V4",
        "database.url_file",
        "database.url_file",
        8,
        12,
    );
}

#[test]
fn database_url_file_missing_empty_or_unreadable_names_key_path_and_state() {
    let dir = tempfile::tempdir().unwrap();
    let body = database_files_in(dir.path(), None);
    let path = dir.path().join("url");
    let findings = file_findings(&body);
    assert_eq!(findings.len(), 1, "{findings:?}");
    assert_eq!(
        findings[0].message,
        format!("database.url_file {}: missing", path.display())
    );
    std::fs::write(&path, " \n\t\n").unwrap();
    assert_eq!(
        file_findings(&body)[0].message,
        format!("database.url_file {}: empty", path.display())
    );
    // A directory in place of the file: unreadable even for root, which ignores mode bits.
    std::fs::remove_file(&path).unwrap();
    std::fs::create_dir(&path).unwrap();
    assert_eq!(
        file_findings(&body)[0].message,
        format!("database.url_file {}: unreadable", path.display())
    );
}

#[test]
fn database_a_postgres_url_passes_and_is_trimmed() {
    let dir = tempfile::tempdir().unwrap();
    for url in ["postgres://u:p@h/db\n", "  postgresql://u:p@h/db  \n\n"] {
        let findings = file_findings(&database_files_in(dir.path(), Some(url)));
        assert!(findings.is_empty(), "{findings:?}");
    }
}

#[test]
fn database_another_scheme_is_refused_naming_only_the_scheme() {
    let dir = tempfile::tempdir().unwrap();
    let body = database_files_in(dir.path(), Some("mysql://user:hunter2@db.internal/x"));
    let findings = file_findings(&body);
    assert_eq!(findings.len(), 1, "{findings:?}");
    let text = findings[0].to_string();
    assert!(
        text.contains("database.url_file") && text.contains("\"mysql\""),
        "{text}"
    );
    for secret in ["hunter2", "db.internal", "user"] {
        assert!(!text.contains(secret), "{text}");
    }
    let body = database_files_in(dir.path(), Some("user:hunter2@db.internal"));
    let text = file_findings(&body)[0].to_string();
    assert!(
        !text.contains("hunter2") && !text.contains("db.internal"),
        "{text}"
    );
}

#[test]
fn database_a_missing_ca_file_is_refused_with_its_path() {
    let dir = tempfile::tempdir().unwrap();
    let mut body = database_files_in(dir.path(), Some("postgres://h/d"));
    body.push_str("ca_file = \"/nonexistent/ca.pem\"\n");
    let findings = file_findings(&body);
    assert_eq!(findings.len(), 1, "{findings:?}");
    assert_eq!(
        findings[0].message,
        "database.ca_file /nonexistent/ca.pem: missing"
    );
}

#[test]
fn database_the_view_shows_paths_and_states_never_the_url() {
    let dir = tempfile::tempdir().unwrap();
    let mut body = database_files_in(dir.path(), Some("postgres://user:hunter2@db.internal/x"));
    body.push_str("ca_file = \"/nonexistent/ca.pem\"\n");
    let config = ok(&host(&body));
    let text = resolved_view(&config).to_string();
    let url = dir.path().join("url");
    assert!(
        text.contains(&format!("database.url_file = {} (readable", url.display())),
        "{text}"
    );
    assert!(
        text.contains("database.ca_file = /nonexistent/ca.pem (missing)"),
        "{text}"
    );
    assert!(text.contains("database.pool_size = 5"), "{text}");
    for secret in ["hunter2", "db.internal", "user:"] {
        assert!(!text.contains(secret), "{text}");
    }
    std::fs::write(&url, "\n").unwrap();
    let text = resolved_view(&config).to_string();
    assert!(
        text.contains(&format!("database.url_file = {} (empty)", url.display())),
        "{text}"
    );
    assert!(!resolved_view(&ok(&host("")))
        .to_string()
        .contains("database"));
}

#[cfg(unix)]
#[test]
fn v14_covers_the_sign_in_secret_files_of_auth() {
    let dir = tempfile::tempdir().unwrap();
    let client = secret_file(dir.path(), "github", 0o644);
    let code = secret_file(dir.path(), "bootstrap", 0o644);
    let body = format!(
        "[auth]\ncallback_url = \"https://o.example/auth/callback\"\nbootstrap_code_file = \"{}\"\n\
         [auth.providers.github]\nclient_id = \"c\"\nclient_secret_file = \"{}\"\n",
        code.display(),
        client.display()
    );
    let text = host(&body);
    let found = check_files(&text, ORIGIN, &ok(&text));
    let keys: Vec<&str> = found
        .iter()
        .filter(|f| f.rule == "V14")
        .map(|f| f.key.as_str())
        .collect();
    assert!(
        keys.contains(&"auth.providers.github.client_secret_file")
            && keys.contains(&"auth.bootstrap_code_file"),
        "{found:#?}"
    );
}

// --- #1952: Claude provider routes (`provider`, `provider_file`) ---

fn claude_entry(extra: &str) -> String {
    host(&format!("[[ai.cli]]\nid = \"claude_code\"\n{extra}"))
}

fn finding<'a>(all: &'a [ConfigError], rule: &str, key: &str) -> &'a ConfigError {
    all.iter()
        .find(|e| e.rule == rule && e.key == key)
        .unwrap_or_else(|| panic!("no {rule} error at {key} in {all:#?}"))
}

#[test]
fn a_claude_provider_with_its_file_parses_for_each_provider() {
    for (name, expected) in [
        ("bedrock", ClaudeProvider::Bedrock),
        ("vertex", ClaudeProvider::Vertex),
        ("foundry", ClaudeProvider::Foundry),
    ] {
        let config = ok(&claude_entry(&format!(
            "provider = \"{name}\"\nprovider_file = \"/s/p\"\n"
        )));
        let cli = &config.ai.cli[0];
        assert_eq!(cli.provider, Some(expected));
        assert_eq!(
            cli.provider_file.as_ref().unwrap().path(),
            std::path::Path::new("/s/p")
        );
    }
}

#[test]
fn an_unknown_or_empty_provider_is_refused_naming_the_allowed_values() {
    for value in ["azure", ""] {
        let all = errors(&claude_entry(&format!(
            "provider = \"{value}\"\nprovider_file = \"/s/p\"\n"
        )));
        assert_eq!(all.len(), 1, "{value:?}: {all:#?}");
        let error = &all[0];
        assert_eq!(error.rule, "type", "{value:?}: {error}");
        assert!(
            error
                .message
                .contains("expected one of `bedrock`, `vertex`, `foundry`"),
            "{value:?}: {error}"
        );
    }
}

#[test]
fn a_provider_without_its_file_or_the_reverse_is_refused() {
    for body in ["provider = \"vertex\"\n", "provider_file = \"/s/p\"\n"] {
        let all = errors(&claude_entry(body));
        let error = finding(&all, "V20", "ai.cli[0].provider");
        assert!(error.message.contains("provider_file"), "{error}");
    }
}

#[test]
fn a_provider_excludes_every_other_claude_credential_route() {
    for other in [
        "api_key_file = \"/s/x\"",
        "sign_in_file = \"/s/x\"",
        "token_file = \"/s/x\"",
        "use_machine_sign_in = true",
    ] {
        let body = format!("provider = \"bedrock\"\nprovider_file = \"/s/p\"\n{other}\n");
        let all = errors(&claude_entry(&body));
        let error = finding(&all, "V20", "ai.cli[0].provider");
        assert!(error.message.contains("excludes"), "{other}: {error}");
    }
}

#[test]
fn a_provider_is_refused_on_an_entry_that_is_not_claude_code() {
    let text =
        host("[[ai.cli]]\nid = \"codex\"\nprovider = \"vertex\"\nprovider_file = \"/s/p\"\n");
    let all = errors(&text);
    let error = finding(&all, "V20", "ai.cli[0].provider");
    assert!(error.message.contains("claude_code"), "{error}");
}

#[test]
fn a_provider_reserves_the_route_variables_in_env_and_session_env() {
    for name in [
        "CLAUDE_CODE_USE_BEDROCK",
        "CLAUDE_CODE_USE_VERTEX",
        "CLAUDE_CODE_USE_FOUNDRY",
        "AWS_SHARED_CREDENTIALS_FILE",
        "GOOGLE_APPLICATION_CREDENTIALS",
        "ANTHROPIC_FOUNDRY_API_KEY",
        "ANTHROPIC_FOUNDRY_AUTH_TOKEN",
        "AWS_BEARER_TOKEN_BEDROCK",
        "AWS_ACCESS_KEY_ID",
        "AWS_SECRET_ACCESS_KEY",
        "AWS_SESSION_TOKEN",
        "CLAUDE_CODE_USE_MANTLE",
        "ANTHROPIC_API_KEY",
        "CLAUDE_CODE_OAUTH_TOKEN",
    ] {
        let body = format!(
            "provider = \"bedrock\"\nprovider_file = \"/s/p\"\nenv = {{ {name} = \"x\" }}\n"
        );
        let all = errors(&claude_entry(&body));
        finding(&all, "V16", &format!("ai.cli[0].env.{name}"));
        let session = format!(
            "[[ai.cli]]\nid = \"claude_code\"\nprovider = \"bedrock\"\nprovider_file = \"/s/p\"\n[session.env]\n{name} = \"x\"\n"
        );
        let all = errors(&host(&session));
        finding(&all, "V16", &format!("session.env.{name}"));
    }
}

#[test]
fn a_provider_route_variable_is_refused_in_the_session_allowlist() {
    let body = "[[ai.cli]]\nid = \"claude_code\"\nprovider = \"bedrock\"\nprovider_file = \"/s/p\"\n[session]\nenv_allowlist = [\"AWS_BEARER_TOKEN_BEDROCK\"]\n";
    let all = errors(&host(body));
    finding(&all, "V16", "session.env_allowlist[0]");
}

#[test]
fn non_secret_provider_settings_in_env_are_allowed() {
    ok(&claude_entry(
        "provider = \"vertex\"\nprovider_file = \"/s/p\"\nenv = { CLOUD_ML_REGION = \"global\", ANTHROPIC_VERTEX_PROJECT_ID = \"p\" }\n",
    ));
}

#[test]
fn a_missing_unreadable_or_empty_provider_file_is_refused_naming_key_and_path_only() {
    let dir = tempfile::tempdir().unwrap();
    let missing = dir.path().join("missing");
    let empty = dir.path().join("empty");
    std::fs::write(&empty, "  \n").unwrap();
    let unreadable = dir.path().join("dir");
    std::fs::create_dir(&unreadable).unwrap();
    for (path, state) in [
        (missing, "missing"),
        (empty, "empty"),
        (unreadable, "unreadable"),
    ] {
        let text = claude_entry(&format!(
            "provider = \"foundry\"\nprovider_file = \"{}\"\n",
            path.display()
        ));
        let found = check_files(&text, ORIGIN, &ok(&text));
        let error = finding(&found, "P1", "ai.cli[0].provider_file");
        assert_eq!(error.severity, Severity::Error);
        assert!(
            error.message.contains(&path.display().to_string()) && error.message.contains(state),
            "{state}: {error}"
        );
    }
}

#[test]
fn a_readable_provider_file_passes_and_its_content_is_never_in_a_message() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("key");
    std::fs::write(&file, "foundry-secret-value\n").unwrap();
    let text = claude_entry(&format!(
        "provider = \"foundry\"\nprovider_file = \"{}\"\n",
        file.display()
    ));
    let found = check_files(&text, ORIGIN, &ok(&text));
    assert!(found.iter().all(|f| f.rule != "P1"), "{found:#?}");
    assert!(!format!("{found:?}").contains("foundry-secret-value"));
}

#[test]
fn the_resolved_view_shows_the_provider_and_file_path_but_never_the_content() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("key");
    std::fs::write(&file, "foundry-secret-value\n").unwrap();
    let config = ok(&claude_entry(&format!(
        "provider = \"foundry\"\nprovider_file = \"{}\"\n",
        file.display()
    )));
    let view = resolved_view(&config);
    let shown = format!("{view}{view:?}");
    assert!(shown.contains("provider foundry"), "{shown}");
    assert!(shown.contains(&file.display().to_string()), "{shown}");
    assert!(!shown.contains("foundry-secret-value"), "{shown}");
}

// --- spec 2286 M1: `session.max_depth`, rule V20 ---

fn with_max_depth(value: &str) -> String {
    host(&format!("[session]\nmax_depth = {value}\n"))
}

#[test]
fn session_max_depth_defaults_to_three_and_takes_one_to_four() {
    assert_eq!(
        ok(&host("")).session.max_depth().get(),
        3,
        "absent is the default 3"
    );
    for n in [1u8, 4] {
        let config = ok(&with_max_depth(&n.to_string()));
        assert_eq!(config.session.max_depth().get(), n, "1 and 4 are in range");
    }
}

#[test]
fn v20_session_max_depth_is_a_whole_number_from_one_to_four() {
    for bad in ["0", "5", "-1", "\"3\"", "2.5"] {
        let error = expect(
            &with_max_depth(bad),
            "V20",
            "max_depth",
            "session.max_depth",
            8,
            13,
        );
        assert_eq!(
            error.message, "`session.max_depth` must be a whole number from 1 to 4",
            "V20 names the setting and the range for {bad}"
        );
    }
}

#[test]
fn the_resolved_view_prints_the_maximum_depth_in_force() {
    let absent = resolved_view(&ok(&host(""))).to_string();
    assert!(
        absent.contains("session.max_depth: 3\n"),
        "default printed: {absent}"
    );
    let set = resolved_view(&ok(&with_max_depth("2"))).to_string();
    assert!(
        set.contains("session.max_depth: 2\n"),
        "set value printed: {set}"
    );
}

// --- spec 2416 M3: `[session.role_rules]` ---

#[test]
fn session_role_rules_default_to_warn_and_take_block_per_row() {
    use crate::platform::mcp::policy::{RoleRow, RoleRules, RuleMode};
    assert_eq!(ok(&host("")).session.role_rules, RoleRules::default());
    let config = ok(&host(
        "[session.role_rules]\nworker_stop = \"block\"\nagent_parent = \"warn\"\n",
    ));
    let rules = config.session.role_rules;
    assert_eq!(rules.mode(RoleRow::WorkerStop), RuleMode::Block);
    assert_eq!(rules.mode(RoleRow::AgentParent), RuleMode::Warn);
    assert_eq!(rules.mode(RoleRow::WorkerDelete), RuleMode::Warn);
}

// --- spec 2449 M4: `[session.start_gate]` ---

#[test]
fn session_start_gate_defaults_to_warn_until_m5_and_takes_its_limits() {
    use crate::platform::mcp::policy::RuleMode;
    use crate::sessions::start_gate::StartGate;
    assert_eq!(ok(&host("")).session.start_gate, StartGate::default());
    // Owner decision D7 (spec 2449): the default is `warn` until M5 of #2286 switches it to `block`.
    assert_eq!(StartGate::default().mode, RuleMode::Warn);
    let warn = ok(&host("[session.start_gate]\nmode = \"warn\"\n"))
        .session
        .start_gate;
    assert_eq!(warn.mode, RuleMode::Warn);
    let gate = ok(&host(
        "[session.start_gate]\nmode = \"block\"\nreserve_mib = 1000\nper_unit_mib = 2000\nmin_available_mib = 300\nmax_load = 7.5\n",
    ))
    .session
    .start_gate;
    assert_eq!(gate.mode, RuleMode::Block);
    assert_eq!((gate.reserve_mib, gate.per_unit_mib), (1000, 2000));
    assert_eq!(
        (gate.min_available_mib, gate.max_load),
        (Some(300), Some(7.5))
    );
}

/// #2814, FR-011: `[kanban]` holds the board's defaults; a bad value is named by its key.
#[test]
fn a_kanban_value_out_of_range_is_named_by_its_key() {
    let text = host("[kanban]\nglobal_cap = 4\n[kanban.limits]\nplan = 1\n[kanban.rules]\nno_checks_green = true\n");
    let defaults = ok(&text).kanban.expect("the table").resolve().unwrap();
    assert_eq!((defaults.global_cap, defaults.limits.plan), (4, 1));
    assert!(defaults.limits.no_checks_green);
    for (table, key) in [
        ("[kanban]\nglobal_cap = 0\n", "kanban.global_cap"),
        ("[kanban.limits]\nplan = 0\n", "kanban.limits.plan"),
        ("[kanban.limits]\nci = 101\n", "kanban.limits.ci"),
        (
            "[kanban.rules]\nmax_ci_bounces = 21\n",
            "kanban.rules.max_ci_bounces",
        ),
        (
            "[kanban.rules]\nfast_path_label = \"\"\n",
            "kanban.rules.fast_path_label",
        ),
    ] {
        let errors = parse(&host(table), "daemon.toml").unwrap_err();
        let shown: Vec<String> = errors.iter().map(ToString::to_string).collect();
        assert!(
            shown.len() == 1 && shown[0].contains(&format!("`{key}` must be")),
            "{table}: {shown:?}"
        );
    }
    assert!(parse(&host("[kanban.limits]\ntodo = 3\n"), "daemon.toml").is_err());
}

#[test]
fn the_coordinator_table_sets_permission_lists_and_refuses_other_keys() {
    let config = ok(&host("[coordinator]\nallow = [\"Bash(ls:*)\"]\nask = []\n"));
    assert_eq!(
        config.coordinator.allow,
        Some(vec!["Bash(ls:*)".to_owned()])
    );
    assert_eq!(config.coordinator.ask, Some(vec![]));
    assert_eq!(ok(&host("")).coordinator, Coordinator::default());
    assert!(diagnose(&host("[coordinator]\nbogus = 1\n"), ORIGIN)
        .0
        .is_none());
}
