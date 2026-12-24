//! The environment that makes git inside a sandbox ignore every inherited credential helper
//! (contracts/git-in-container.md §1, FR-004).

use std::collections::BTreeMap;

/// The environment block for git in a sandbox. `GIT_CONFIG_COUNT` entries are read after every
/// file, so the empty `credential.helper` resets the list the host's configuration built up: git
/// helpers accumulate, and an empty value is the only thing that clears them. Then the in-container
/// helper is added for `base` alone, with the repository path sent to it, and the SSH forms of
/// `base`'s remote are rewritten to HTTPS, so the host's own configuration is never touched (FR-007).
pub fn git_env(base: &str) -> BTreeMap<String, String> {
    git_env_with_helper(base, "micold-daemon")
}

/// [`git_env`] with the daemon named by `daemon` (a command word the shell git runs the helper
/// through expands): a pod's daemon is not on `PATH`, so the client names its build directory.
pub fn git_env_with_helper(base: &str, daemon: &str) -> BTreeMap<String, String> {
    git_env_with_helper_rewriting(base, daemon, true)
}

/// [`git_env_with_helper`] with the SSH-to-HTTPS rewrites of `base`'s remote only when
/// `rewrite_ssh`: a task's environment has none (#2126 M5b), a project with no token must keep
/// reaching its SSH submodules with the user's key.
pub fn git_env_with_helper_rewriting(
    base: &str,
    daemon: &str,
    rewrite_ssh: bool,
) -> BTreeMap<String, String> {
    let base = base.trim_end_matches('/');
    let mut entries = vec![
        ("credential.helper".to_string(), String::new()),
        (
            format!("credential.{base}.helper"),
            format!("!{daemon} git-credential"),
        ),
        (format!("credential.{base}.useHttpPath"), "true".to_string()),
    ];
    if rewrite_ssh {
        for ssh in GITHUB_SSH_FORMS {
            entries.push((format!("url.{base}/.insteadOf"), ssh.to_string()));
        }
    }
    helper_env(entries)
}

/// The SSH forms of a GitHub remote that the rewrites turn into HTTPS.
const GITHUB_SSH_FORMS: [&str; 2] = ["git@github.com:", "ssh://git@github.com/"];

/// [`git_env_with_helper_rewriting`] for a task's session and shells (#2126 M6): when `rewrite_ssh`,
/// a fetch of a GitHub SSH remote goes over HTTPS with the task's token, but a push keeps its SSH
/// URL (`pushInsteadOf` back to itself), so an SSH origin still pushes with the user's own key
/// (review A F8). An HTTPS remote is untouched and pushes with the token.
///
/// `identity` (the project's git author, 2126 FR-023) is carried as [`identity_env`] variables, and
/// `user.useConfigOnly=true` stops git inventing one from the user and host when none resolves
/// (#2248): the variables beat every file, so the order's identity beats the shared copy.
pub fn git_env_for_task(
    base: &str,
    daemon: &str,
    rewrite_ssh: bool,
    identity: Option<(&str, &str)>,
) -> BTreeMap<String, String> {
    let mut env = git_env_with_helper_rewriting(base, daemon, rewrite_ssh);
    let mut next: usize = env["GIT_CONFIG_COUNT"].parse().unwrap_or(0);
    // A forge other than GitHub (the kind e2e's fake, `MICOLD_GITHUB_GIT_URL`) is reached for every
    // `https://github.com/` URL, a submodule's included, so the task's git never leaves it.
    let forge = base.trim_end_matches('/');
    if forge != super::GITHUB_BASE {
        env.insert(
            format!("GIT_CONFIG_KEY_{next}"),
            format!("url.{forge}/.insteadOf"),
        );
        env.insert(
            format!("GIT_CONFIG_VALUE_{next}"),
            format!("{}/", super::GITHUB_BASE),
        );
        next += 1;
    }
    if rewrite_ssh {
        for ssh in GITHUB_SSH_FORMS {
            env.insert(
                format!("GIT_CONFIG_KEY_{next}"),
                format!("url.{ssh}.pushInsteadOf"),
            );
            env.insert(format!("GIT_CONFIG_VALUE_{next}"), ssh.to_string());
            next += 1;
        }
    }
    if let Some((name, email)) = identity {
        env.extend(identity_env(name, email));
    }
    env.insert(
        format!("GIT_CONFIG_KEY_{next}"),
        USE_CONFIG_ONLY.to_string(),
    );
    env.insert(format!("GIT_CONFIG_VALUE_{next}"), "true".to_string());
    next += 1;
    env.insert("GIT_CONFIG_COUNT".to_string(), next.to_string());
    env
}

/// The key that makes git refuse to invent an author from the user and host (#2248).
const USE_CONFIG_ONLY: &str = "user.useConfigOnly";

/// The project's git author as `GIT_AUTHOR_*`/`GIT_COMMITTER_*` variables, never `GIT_CONFIG_*`
/// entries: they cannot collide with the `GIT_CONFIG_COUNT` block a session already has, and a
/// task with no token still commits as the project's author (#2248). They beat every config file,
/// and `user.useConfigOnly` does not refuse an author given this way.
pub fn identity_env(name: &str, email: &str) -> BTreeMap<String, String> {
    [
        ("GIT_AUTHOR_NAME", name),
        ("GIT_AUTHOR_EMAIL", email),
        ("GIT_COMMITTER_NAME", name),
        ("GIT_COMMITTER_EMAIL", email),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_string(), v.to_string()))
    .collect()
}

/// The `GIT_CONFIG_*` block of `entries`, with prompts off: a missing credential fails at once
/// instead of waiting on a prompt no one sees.
fn helper_env(entries: Vec<(String, String)>) -> BTreeMap<String, String> {
    let mut env = BTreeMap::from([
        ("GIT_CONFIG_COUNT".to_string(), entries.len().to_string()),
        ("GIT_TERMINAL_PROMPT".to_string(), "0".to_string()),
    ]);
    for (i, (key, value)) in entries.into_iter().enumerate() {
        env.insert(format!("GIT_CONFIG_KEY_{i}"), key);
        env.insert(format!("GIT_CONFIG_VALUE_{i}"), value);
    }
    env
}

/// The session variable that names the configuration file the helper reads on every call (R8).
pub const CONFIG_ENV: &str = "MICOLD_DAEMON_CONFIG";
/// The session variable that carries the helpers the session's git named before our reset, one per
/// line, for the helper to run when no configured token matches (research D7).
pub const FALLBACK_ENV: &str = "MICOLD_GIT_FALLBACK_HELPERS";

/// What a session's git needs from the configuration (#1530, FR-010, research D7).
#[derive(Debug, Clone, Copy)]
pub struct SessionGit<'a> {
    /// The web base of each token's forge, once each (`https://github.com`).
    pub bases: &'a [String],
    /// The command word the shell git runs the helper through expands.
    pub daemon: &'a str,
    /// The configuration file the helper reads.
    pub config: &'a str,
    /// `[git] isolate_host_helpers`: clear every inherited helper.
    pub isolate: bool,
    /// `[git] ssh_to_https`.
    pub ssh_to_https: bool,
    /// The helpers the session's git named before the reset, for a daemon that does not isolate.
    pub fallback: &'a [String],
}

/// `host` of `base` without a port: the form `git@<host>:` uses.
fn ssh_host(base: &str) -> &str {
    let rest = base.split_once("://").map_or(base, |(_, rest)| rest);
    rest.split(':').next().unwrap_or(rest)
}

/// The environment of a session's git for the daemon's configuration. A sandbox (`isolate`)
/// always resets the inherited helpers (#1002 FR-004). Otherwise nothing changes until a token is
/// configured, and then the list is reset, our helper added for each token's forge and the
/// session's own helpers handed to ours as the fallback. `ssh_to_https` rewrites each forge's SSH
/// forms, only with at least one token.
pub fn session_git_env(git: &SessionGit<'_>) -> BTreeMap<String, String> {
    if !git.isolate && git.bases.is_empty() {
        return BTreeMap::new();
    }
    // A sandbox clears every helper. Otherwise only each token forge's list is reset, so the
    // session's helpers for any other host keep answering.
    let mut entries = if git.isolate {
        vec![("credential.helper".to_string(), String::new())]
    } else {
        Vec::new()
    };
    for base in git.bases {
        if !git.isolate {
            entries.push((format!("credential.{base}.helper"), String::new()));
        }
        entries.push((
            format!("credential.{base}.helper"),
            format!("!{} git-credential", git.daemon),
        ));
        entries.push((format!("credential.{base}.useHttpPath"), "true".to_string()));
        if git.ssh_to_https {
            let host = ssh_host(base);
            for form in [format!("git@{host}:"), format!("ssh://git@{host}/")] {
                entries.push((format!("url.{base}/.insteadOf"), form));
            }
        }
    }
    if git.isolate {
        // An isolated session never gets an author invented from its user and host (#2248).
        entries.push((USE_CONFIG_ONLY.to_string(), "true".to_string()));
    }
    let mut env = BTreeMap::from([
        ("GIT_CONFIG_COUNT".to_string(), entries.len().to_string()),
        (CONFIG_ENV.to_string(), git.config.to_string()),
    ]);
    if git.isolate {
        // A missing credential fails at once instead of waiting on a prompt no one sees.
        env.insert("GIT_TERMINAL_PROMPT".to_string(), "0".to_string());
    } else if !git.fallback.is_empty() {
        env.insert(FALLBACK_ENV.to_string(), git.fallback.join("\n"));
    }
    for (i, (key, value)) in entries.into_iter().enumerate() {
        env.insert(format!("GIT_CONFIG_KEY_{i}"), key);
        env.insert(format!("GIT_CONFIG_VALUE_{i}"), value);
    }
    env
}

/// The helpers in the output of `git config --get-all credential[.<base>].helper`: an empty value
/// resets what came before it, as git does.
pub fn parse_helper_list(output: &str) -> Vec<String> {
    let mut helpers = Vec::new();
    for line in output.lines() {
        let line = line.trim();
        if line.is_empty() {
            helpers.clear();
        } else {
            helpers.push(line.to_string());
        }
    }
    helpers
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::access::scoped_credential::GITHUB_BASE;

    #[test]
    fn a_task_on_another_forge_rewrites_github_urls_to_it() {
        let env = git_env_for_task("http://fake:8080", "d", false, None);
        assert_eq!(env["GIT_CONFIG_COUNT"], "5");
        assert_eq!(
            env["GIT_CONFIG_KEY_1"],
            "credential.http://fake:8080.helper"
        );
        assert_eq!(env["GIT_CONFIG_KEY_3"], "url.http://fake:8080/.insteadOf");
        assert_eq!(env["GIT_CONFIG_VALUE_3"], "https://github.com/");
        let github = git_env_for_task(GITHUB_BASE, "d", false, None);
        assert_eq!(github["GIT_CONFIG_COUNT"], "4");
    }

    #[test]
    fn the_credential_helper_list_is_reset_through_the_config_env() {
        let env = git_env(GITHUB_BASE);
        assert_eq!(env["GIT_CONFIG_COUNT"], "5");
        assert_eq!(env["GIT_CONFIG_KEY_0"], "credential.helper");
        assert_eq!(env["GIT_CONFIG_VALUE_0"], "");
    }

    #[test]
    fn the_scoped_helper_is_added_for_the_base_with_the_repository_path() {
        let env = git_env(GITHUB_BASE);
        let pair = |i: usize| {
            (
                env[&format!("GIT_CONFIG_KEY_{i}")].as_str(),
                env[&format!("GIT_CONFIG_VALUE_{i}")].as_str(),
            )
        };
        assert_eq!(
            pair(1),
            (
                "credential.https://github.com.helper",
                "!micold-daemon git-credential"
            )
        );
        assert_eq!(
            pair(2),
            ("credential.https://github.com.useHttpPath", "true")
        );
        assert_eq!(
            pair(3),
            ("url.https://github.com/.insteadOf", "git@github.com:")
        );
        assert_eq!(
            pair(4),
            ("url.https://github.com/.insteadOf", "ssh://git@github.com/")
        );
    }

    #[test]
    fn git_never_prompts() {
        assert_eq!(git_env(GITHUB_BASE)["GIT_TERMINAL_PROMPT"], "0");
    }

    #[test]
    fn no_ssh_key_or_agent_is_named() {
        let env = git_env(GITHUB_BASE);
        assert!(!env.contains_key("GIT_SSH_COMMAND"));
        assert!(!env.contains_key("SSH_AUTH_SOCK"));
    }

    fn session<'a>(bases: &'a [String], isolate: bool, fallback: &'a [String]) -> SessionGit<'a> {
        SessionGit {
            bases,
            daemon: "micold-daemon",
            config: "/etc/daemon.toml",
            isolate,
            ssh_to_https: true,
            fallback,
        }
    }

    fn entries(env: &BTreeMap<String, String>) -> Vec<(&str, &str)> {
        let count: usize = env["GIT_CONFIG_COUNT"].parse().unwrap();
        (0..count)
            .map(|i| {
                (
                    env[&format!("GIT_CONFIG_KEY_{i}")].as_str(),
                    env[&format!("GIT_CONFIG_VALUE_{i}")].as_str(),
                )
            })
            .collect()
    }

    #[test]
    fn a_sandbox_clears_inherited_helpers_even_with_no_token() {
        let env = session_git_env(&session(&[], true, &[]));
        assert_eq!(
            entries(&env),
            [("credential.helper", ""), ("user.useConfigOnly", "true")]
        );
        assert_eq!(env["GIT_TERMINAL_PROMPT"], "0");
        assert_eq!(env[CONFIG_ENV], "/etc/daemon.toml");
    }

    #[test]
    fn a_host_session_with_no_token_is_left_untouched() {
        assert!(session_git_env(&session(&[], false, &["osxkeychain".into()])).is_empty());
    }

    #[test]
    fn a_host_session_with_a_token_resets_adds_ours_and_passes_the_fallback() {
        let bases = ["https://github.com".to_string()];
        let fallback = [
            "osxkeychain".to_string(),
            "!gh auth git-credential".to_string(),
        ];
        let env = session_git_env(&session(&bases, false, &fallback));
        assert_eq!(
            entries(&env)[0],
            ("credential.https://github.com.helper", "")
        );
        assert!(!entries(&env).contains(&("credential.helper", "")));
        assert_eq!(
            entries(&env)[1],
            (
                "credential.https://github.com.helper",
                "!micold-daemon git-credential"
            )
        );
        assert_eq!(env[FALLBACK_ENV], "osxkeychain\n!gh auth git-credential");
        assert!(!env.contains_key("GIT_TERMINAL_PROMPT"));
    }

    #[test]
    fn the_ssh_rewrite_is_per_host_and_can_be_turned_off() {
        let bases = [
            "https://github.com".to_string(),
            "https://ghe.example".to_string(),
            "http://127.0.0.1:4000".to_string(),
        ];
        let env = session_git_env(&session(&bases, true, &[]));
        let rewrites: Vec<_> = entries(&env)
            .into_iter()
            .filter(|(k, _)| k.starts_with("url."))
            .collect();
        assert_eq!(rewrites.len(), 6);
        assert!(rewrites.contains(&("url.https://ghe.example/.insteadOf", "git@ghe.example:")));
        assert!(rewrites.contains(&(
            "url.http://127.0.0.1:4000/.insteadOf",
            "ssh://git@127.0.0.1/"
        )));
        let mut off = session(&bases, true, &[]);
        off.ssh_to_https = false;
        assert!(!entries(&session_git_env(&off))
            .iter()
            .any(|(k, _)| k.starts_with("url.")));
    }

    #[test]
    fn a_task_with_an_identity_carries_it_and_never_invents_one() {
        let env = git_env_for_task(GITHUB_BASE, "d", false, Some(("Ada L", "ada@example.org")));
        for key in ["GIT_AUTHOR_NAME", "GIT_COMMITTER_NAME"] {
            assert_eq!(env[key], "Ada L");
        }
        for key in ["GIT_AUTHOR_EMAIL", "GIT_COMMITTER_EMAIL"] {
            assert_eq!(env[key], "ada@example.org");
        }
        let all = entries(&env);
        assert!(all.contains(&("user.useConfigOnly", "true")), "{all:?}");
        assert!(!all.iter().any(|(k, _)| k.starts_with("user.name")));
        let bare = git_env_for_task(GITHUB_BASE, "d", false, None);
        assert!(!bare.contains_key("GIT_AUTHOR_NAME"));
        assert!(entries(&bare).contains(&("user.useConfigOnly", "true")));
    }

    #[test]
    fn an_identity_only_env_has_the_author_variables_and_no_config_block() {
        let env = identity_env("Ada L", "ada@example.org");
        assert_eq!(env.len(), 4, "{env:?}");
        assert_eq!(env["GIT_COMMITTER_EMAIL"], "ada@example.org");
        assert!(!env.keys().any(|k| k.starts_with("GIT_CONFIG")), "{env:?}");
    }

    #[test]
    fn an_identity_only_env_merged_over_a_session_block_keeps_the_block() {
        let bases = ["https://github.com".to_string()];
        let mut env = session_git_env(&session(&bases, true, &[]));
        let before = env.clone();
        env.extend(identity_env("Ada L", "ada@example.org"));
        for (k, v) in &before {
            assert_eq!(env[k], *v, "{k} survives the identity");
        }
        assert!(entries(&env).contains(&("credential.helper", "")));
    }

    #[test]
    fn a_host_session_with_a_token_gets_no_use_config_only() {
        let bases = ["https://github.com".to_string()];
        let env = session_git_env(&session(&bases, false, &[]));
        assert!(!entries(&env).iter().any(|(k, _)| k.starts_with("user.")));
    }

    #[test]
    fn captured_helpers_honour_an_empty_reset() {
        assert_eq!(parse_helper_list("a\n\nb\n!c d\n"), ["b", "!c d"]);
        assert!(parse_helper_list("").is_empty());
    }
}
