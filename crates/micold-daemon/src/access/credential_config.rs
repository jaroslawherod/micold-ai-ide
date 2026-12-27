//! What `micold-daemon git-credential get` answers from the configuration (#1530, FR-008, FR-010,
//! research D6, D7). Stateless: the file, the token files and the reach cache are read on every
//! call, so a replaced token is used by the very next git command (SC-004).

use std::io::{Read, Write};
use std::path::Path;
use std::process::{Command, Stdio};

use micold_core::access::scoped_credential::helper::{
    repo_key, split_base, CredentialRequest, CREDENTIAL_USERNAME,
};
use micold_core::access::scoped_credential::pat::{Reply, Transport};
use micold_core::access::scoped_credential::reach::{
    api_base, discover, fingerprint, forge_base, should_fetch, ReachCache, ReachEntry,
};
use micold_core::access::scoped_credential::{SecretToken, UnixTime};
use micold_core::platform::daemon_config::matching::{choose, parse_token_file, Candidate};
use micold_core::platform::daemon_config::{DaemonConfig, GithubToken, DEFAULT_FORGE_HOST};
use micold_core::platform::process::no_window;
use micold_core::trackers::github::GithubRepo;

/// The file the reach cache lives in, under the data directory.
pub const REACH_FILE: &str = "github-reach.json";

/// GitHub's REST API over HTTPS (`ureq` 3): a 10 second budget, no redirect, a non-2xx status is an
/// `Ok` reply. The request shape is the client's (`micold_client::pat_source::UreqTransport`).
pub struct UreqTransport {
    egress: crate::sessions::session_extras::Egress,
}

impl Default for UreqTransport {
    /// The CA bundle and proxy the daemon's configuration names (#1536, FR-037).
    fn default() -> Self {
        Self {
            egress: crate::sessions::session_extras::Egress::load(
                crate::platform::settings::current().config_path.as_deref(),
            ),
        }
    }
}

impl UreqTransport {
    fn agent_for(&self, url: &str) -> ureq::Agent {
        let host = url
            .split_once("://")
            .map_or(url, |(_, rest)| rest)
            .split(['/', ':'])
            .next()
            .unwrap_or_default();
        let base = ureq::Agent::config_builder()
            .timeout_global(Some(std::time::Duration::from_secs(10)))
            .max_redirects(0)
            .http_status_as_error(false);
        self.egress.agent(base, host)
    }
}

impl Transport for UreqTransport {
    fn get(&self, url: &str, token: &SecretToken) -> Result<Reply, String> {
        let failure = |e: ureq::Error| match e {
            ureq::Error::Timeout(_) => "timed out".to_string(),
            other => {
                micold_core::access::scoped_credential::pat::short_error(&other.to_string(), token)
            }
        };
        let mut response = self
            .agent_for(url)
            .get(url)
            .header("Authorization", format!("Bearer {}", token.expose()))
            .header("Accept", "application/vnd.github+json")
            .header("X-GitHub-Api-Version", "2022-11-28")
            .header("User-Agent", "micold-ai-ide")
            .call()
            .map_err(failure)?;
        let status = response.status().as_u16();
        let body = response.body_mut().read_to_string().map_err(failure)?;
        Ok(Reply {
            status,
            headers: Vec::new(),
            body,
        })
    }
}

/// Add the GitHub token a web client stored on this machine (#2061 M5d2) to `config`'s tokens as a
/// `github.com` entry, while the "GitHub tokens" opt-in is on and a token is stored. The entry
/// goes last, so a token the file names for a repository wins. Read on every call, like the file.
pub fn with_stored_token(config: &mut DaemonConfig) {
    let data_dir = config
        .daemon
        .data_dir
        .clone()
        .or_else(micold_core::platform::paths::data_dir);
    let stored = data_dir
        .map(|dir| micold_core::trackers::github_tokens::dir_in(&dir))
        .and_then(|dir| micold_core::trackers::github_tokens::active_entry(&dir));
    config.github.tokens.extend(stored);
}

/// The forge base a token is for.
fn base_of(token: &GithubToken) -> String {
    forge_base(token.host.as_deref().unwrap_or(DEFAULT_FORGE_HOST))
}

/// Whether the request is for `base`: same scheme, same host (and port), ignoring case.
fn is_for(base: &str, request: &CredentialRequest) -> bool {
    let Some((scheme, host)) = split_base(base) else {
        return false;
    };
    request.protocol.as_deref() == Some(scheme)
        && request
            .host
            .as_deref()
            .is_some_and(|h| h.eq_ignore_ascii_case(host))
}

/// The token to answer `request` with, as git's `username=`/`password=` lines; `None` when no
/// configured token applies. `cache` is where the reach is kept (none: not kept).
pub fn answer(
    config: &DaemonConfig,
    cache: Option<&Path>,
    request: &CredentialRequest,
    now: UnixTime,
    transport: &dyn Transport,
) -> Option<String> {
    let (owner, name) = repo_key(request.path.as_deref()?)?;
    let repo = GithubRepo::from_remote_url(&format!("https://github.com/{owner}/{name}"))?;
    let key = format!("{owner}/{name}");

    // The tokens of this forge, read now: (index in the file, token, expiry).
    let mut found: Vec<(&GithubToken, String, bool)> = Vec::new();
    for token in &config.github.tokens {
        if !is_for(&base_of(token), request) {
            continue;
        }
        let Some((secret, expires_at)) = token
            .token_file
            .read()
            .ok()
            .and_then(|s| parse_token_file(s.expose()))
        else {
            continue;
        };
        found.push((token, secret, expires_at.is_some_and(|at| at <= now)));
    }
    if found.is_empty() {
        return None;
    }

    let mut store = cache.map(ReachCache::load).unwrap_or_default();
    let mut changed = false;
    let mut reach: Vec<Option<Vec<String>>> = Vec::new();
    for (token, secret, expired) in &found {
        // A filtered token is used for what its filter names; only an unfiltered one needs the
        // reach, and only while it can still be used.
        let wanted = token.repos.as_deref().is_none_or(<[_]>::is_empty) && !expired;
        if !wanted {
            reach.push(None);
            continue;
        }
        let id = fingerprint(secret);
        let entry = store.entry(&id).cloned();
        let mut entry = match entry {
            Some(entry) if !should_fetch(Some(&entry), &key, now) => entry,
            known => {
                let base = api_base(token.host.as_deref().unwrap_or(DEFAULT_FORGE_HOST));
                let mut entry = known.unwrap_or(ReachEntry {
                    fingerprint: id.clone(),
                    ..ReachEntry::default()
                });
                // A failed request keeps the last answer and still counts as an attempt, so an
                // offline machine asks once a minute, not on every git command.
                entry.last_miss_fetch_at = now;
                if let Ok(repos) = discover(transport, &base, &SecretToken::new(secret)) {
                    entry.repos = repos;
                    entry.fetched_at = now;
                }
                changed = true;
                entry
            }
        };
        entry.fingerprint = id;
        reach.push(Some(entry.repos.clone()));
        store.put(entry);
    }
    if changed {
        if let Some(path) = cache {
            store.retain(
                &config
                    .github
                    .tokens
                    .iter()
                    .filter_map(|t| t.token_file.read().ok())
                    .filter_map(|s| parse_token_file(s.expose()))
                    .map(|(secret, _)| fingerprint(&secret))
                    .collect::<Vec<_>>(),
            );
            let _ = store.save(path);
        }
    }

    let candidates: Vec<Candidate<'_>> = found
        .iter()
        .zip(&reach)
        .map(|((token, _, expired), reach)| Candidate {
            name: &token.name,
            repos: token.repos.as_deref().unwrap_or(&[]),
            expired: *expired,
            reach: reach.as_deref(),
        })
        .collect();
    let used = choose(&candidates, &repo).used?;
    Some(format!(
        "username={CREDENTIAL_USERNAME}\npassword={}\n",
        found[used].1
    ))
}

/// The shell command for one helper of git's configuration, with the verb: `!cmd` is a shell
/// command, an absolute path is run as it is, and a bare name is `git credential-<name>`.
fn helper_command(helper: &str) -> String {
    if let Some(command) = helper.strip_prefix('!') {
        format!("{command} get")
    } else if helper.starts_with('/') {
        format!("'{}' get", helper.replace('\'', r"'\''"))
    } else {
        format!("git credential-{helper} get")
    }
}

/// The helpers the session's git named before the reset, from [`FALLBACK_ENV`].
pub fn fallback_helpers(value: Option<&str>) -> Vec<String> {
    value
        .unwrap_or_default()
        .lines()
        .filter(|l| !l.is_empty())
        .map(str::to_string)
        .collect()
}

/// Asks each helper in turn with the request git made; the first that answers with a password
/// wins. What a helper prints is passed through as it is.
pub fn run_fallback(helpers: &[String], request: &str) -> String {
    for helper in helpers {
        let mut child = no_window(&mut Command::new("sh"))
            .arg("-c")
            .arg(helper_command(helper))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn();
        let Ok(child) = child.as_mut() else {
            continue;
        };
        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(request.as_bytes());
            let _ = stdin.write_all(b"\n");
        }
        let mut out = String::new();
        if let Some(mut stdout) = child.stdout.take() {
            let _ = stdout.read_to_string(&mut out);
        }
        let _ = child.wait();
        if out.lines().any(|l| l.starts_with("password=")) {
            return out;
        }
    }
    String::new()
}

/// The git environment of one task's processes (#2126 M5b, FR-011): the one place that names it.
/// A session of a work order, its shell and a clone's git child get exactly this, so their git asks
/// the task's own socket and no other credential: the inherited helpers are reset, the helper for
/// `base` is `daemon git-credential` (which reads [`crate::access::task_tokens::TASK_SOCK_ENV`]), and
/// nothing is written to a git config file. M15 (the session environment allowlist) lists these
/// names as daemon-set; M16 adds the relay's variables beside them.
pub fn task_env(
    base: &str,
    daemon: &Path,
    task: &crate::access::task_tokens::TaskEnv,
    rewrite_ssh: bool,
    identity: Option<&micold_core::workspaces::project_registry::GitIdentity>,
) -> Vec<(String, String)> {
    let word = shell_quote(&daemon.to_string_lossy());
    let identity = identity.map(|i| (i.name.as_str(), i.email.as_str()));
    let mut env: Vec<(String, String)> =
        micold_core::access::scoped_credential::git_env::git_env_for_task(
            base,
            &word,
            rewrite_ssh,
            identity,
        )
        .into_iter()
        .collect();
    env.push((
        crate::access::task_tokens::TASK_ID_ENV.to_owned(),
        task.id.clone(),
    ));
    env.push((
        crate::access::task_tokens::TASK_HOST_ENV.to_owned(),
        bare_host(base),
    ));
    env.push((
        crate::access::task_tokens::TASK_SOCK_ENV.to_owned(),
        task.sock.to_string_lossy().into_owned(),
    ));
    env
}

/// The `-c` pairs and environment that make the task's socket the only credential source of one
/// git child (add-by-URL clone, #2126 M5b, FR-011): the config pairs of [`task_env`] as `-c`
/// options, so no global config is read or written, plus the two task variables.
pub fn task_git_child(
    base: &str,
    daemon: &Path,
    task: &crate::access::task_tokens::TaskEnv,
) -> (Vec<String>, Vec<(String, String)>) {
    let mut config = vec![
        "credential.helper=".to_owned(),
        format!("credential.{base}.useHttpPath=true"),
    ];
    config.push(format!(
        "credential.{}.helper=!{} git-credential",
        base.trim_end_matches('/'),
        shell_quote(&daemon.to_string_lossy())
    ));
    let env = task_env(base, daemon, task, false, None)
        .into_iter()
        .filter(|(k, _)| k.starts_with("MICOLD_TASK_"))
        .collect();
    (config, env)
}

/// The `-c` pairs that make a GitHub submodule named by an SSH URL (`git@github.com:owner/repo`,
/// `ssh://git@github.com/owner/repo`) fetch over HTTPS from `base`, where a task's token applies
/// (#2126 M5b, FR-011). For one worktree create's git commands, and only with a token in hand: no
/// git config file is written, and without a token, or with `[git] ssh_to_https` off
/// (`ssh_to_https` false), nothing is rewritten.
pub fn ssh_rewrites(base: &str, ssh_to_https: bool) -> Vec<String> {
    if !ssh_to_https {
        return Vec::new();
    }
    let base = base.trim_end_matches('/');
    ["git@github.com:", "ssh://git@github.com/"]
        .iter()
        .map(|ssh| format!("url.{base}/.insteadOf={ssh}"))
        .collect()
}

/// The host of a forge's web base, without scheme, port or path: `https://ghe.example:8443/` is
/// `ghe.example`. What a task's `gh` checks a repository's `origin` against.
pub fn bare_host(base: &str) -> String {
    let rest = base.split_once("://").map_or(base, |(_, rest)| rest);
    let authority = rest.split('/').next().unwrap_or(rest);
    let authority = authority.rsplit_once('@').map_or(authority, |(_, h)| h);
    authority
        .split(':')
        .next()
        .unwrap_or(authority)
        .to_ascii_lowercase()
}

/// `text` as one shell word.
fn shell_quote(text: &str) -> String {
    format!("'{}'", text.replace('\'', "'\\''"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn a_helper_is_run_the_way_git_runs_it() {
        assert_eq!(
            helper_command("osxkeychain"),
            "git credential-osxkeychain get"
        );
        assert_eq!(
            helper_command("!gh auth git-credential"),
            "gh auth git-credential get"
        );
        assert_eq!(helper_command("/opt/h"), "'/opt/h' get");
    }

    /// F2 (review A): a task's environment rewrites no SSH URL; that is a worktree create's own
    /// pairs, and only with a token ([`ssh_rewrites`]).
    #[test]
    fn a_task_environment_rewrites_no_ssh_url() {
        let task = crate::access::task_tokens::TaskEnv {
            id: "t".to_owned(),
            sock: "/run/t/sock".into(),
        };
        let env = task_env(
            "https://github.com",
            Path::new("/bin/d"),
            &task,
            false,
            None,
        );
        let rewriting: Vec<_> = env
            .iter()
            .filter(|(k, v)| {
                k.contains("insteadOf") || v.contains("insteadOf") || v.contains("git@")
            })
            .collect();
        assert!(rewriting.is_empty(), "{rewriting:?}");
    }

    /// #2126 M6 review A F8: a task with a token fetches a GitHub SSH remote over HTTPS with it,
    /// but pushes to an SSH origin go on over SSH with the user's key; an HTTPS origin pushes over
    /// HTTPS as before.
    #[test]
    fn a_task_with_a_token_fetches_ssh_over_https_but_pushes_over_ssh() {
        let task = crate::access::task_tokens::TaskEnv {
            id: "t".to_owned(),
            sock: "/run/t/sock".into(),
        };
        let env = task_env("https://github.com", Path::new("/bin/d"), &task, true, None);
        let repo = tempfile::tempdir().unwrap();
        let git = |args: &[&str]| {
            let out = std::process::Command::new("git")
                .args(args)
                .current_dir(repo.path())
                .env("GIT_CONFIG_NOSYSTEM", "1")
                .env("HOME", repo.path())
                .envs(env.iter().map(|(k, v)| (k.as_str(), v.as_str())))
                .output()
                .unwrap();
            String::from_utf8_lossy(&out.stdout).trim().to_owned()
        };
        git(&["init", "-q"]);
        git(&["remote", "add", "origin", "git@github.com:o/r.git"]);
        git(&["remote", "add", "web", "https://github.com/o/w.git"]);
        assert_eq!(
            git(&["remote", "get-url", "origin"]),
            "https://github.com/o/r.git"
        );
        assert_eq!(
            git(&["remote", "get-url", "--push", "origin"]),
            "git@github.com:o/r.git"
        );
        assert_eq!(
            git(&["remote", "get-url", "--push", "web"]),
            "https://github.com/o/w.git"
        );
    }

    #[test]
    fn ssh_rewrites_follow_the_setting_and_the_host_is_bare() {
        assert_eq!(ssh_rewrites("https://github.com/", true).len(), 2);
        assert!(ssh_rewrites("https://github.com", false).is_empty());
        assert_eq!(bare_host("https://GHE.example:8443/x"), "ghe.example");
        assert_eq!(bare_host("http://127.0.0.1:4000"), "127.0.0.1");
    }

    #[test]
    fn the_fallback_list_drops_empty_lines() {
        assert_eq!(fallback_helpers(Some("a\n\n!b c\n")), ["a", "!b c"]);
        assert!(fallback_helpers(None).is_empty());
    }

    #[test]
    fn a_fallback_helper_that_answers_wins_and_one_that_does_not_is_passed() {
        let request = "protocol=https\nhost=github.com\n";
        let helpers = [
            "!echo nothing >/dev/null; true".to_string(),
            "!printf 'username=u\\npassword=p\\n'; true".to_string(),
        ];
        assert_eq!(run_fallback(&helpers, request), "username=u\npassword=p\n");
        assert_eq!(run_fallback(&helpers[..1], request), "");
    }

    use micold_core::access::scoped_credential::reach::REFRESH_SECS;
    use std::collections::VecDeque;
    use std::sync::Mutex;

    /// A forge that answers `/user/repos` from a script (`Err`: unreachable) and counts the asks.
    struct Forge(Mutex<VecDeque<Result<Vec<&'static str>, String>>>);

    impl Forge {
        fn new(answers: Vec<Result<Vec<&'static str>, String>>) -> Self {
            Self(Mutex::new(answers.into()))
        }
        fn left(&self) -> usize {
            self.0.lock().unwrap().len()
        }
    }

    impl Transport for Forge {
        fn get(&self, _: &str, _: &SecretToken) -> Result<Reply, String> {
            let repos = self
                .0
                .lock()
                .unwrap()
                .pop_front()
                .expect("an unscripted ask")?;
            let items: Vec<String> = repos
                .iter()
                .map(|r| format!(r#"{{"full_name":"{r}"}}"#))
                .collect();
            Ok(Reply {
                status: 200,
                headers: Vec::new(),
                body: format!("[{}]", items.join(",")),
            })
        }
    }

    /// One unfiltered token on `http://forge.test`, read from `any.tok`.
    struct Host {
        dir: tempfile::TempDir,
        config: DaemonConfig,
    }

    impl Host {
        fn new(token: &str) -> Self {
            let dir = tempfile::tempdir().unwrap();
            std::fs::write(dir.path().join("any.tok"), token).unwrap();
            std::fs::set_permissions(
                dir.path().join("any.tok"),
                std::os::unix::fs::PermissionsExt::from_mode(0o600),
            )
            .unwrap();
            std::fs::write(
                dir.path().join("daemon.toml"),
                format!(
                    "schema = 1\n\n[daemon]\nname = \"t\"\nkind = \"kubernetes\"\ndata_dir = '{d}'\n\n[[github.tokens]]\nname = \"any\"\ntoken_file = '{d}/any.tok'\nhost = \"http://forge.test\"\n",
                    d = dir.path().display()
                ),
            )
            .unwrap();
            let config = crate::platform::config_load::load_file(&dir.path().join("daemon.toml"))
                .unwrap()
                .config;
            Self { dir, config }
        }

        fn replace_token(&self, token: &str) {
            std::fs::write(self.dir.path().join("any.tok"), token).unwrap();
        }

        fn cache_file(&self) -> std::path::PathBuf {
            self.dir.path().join(REACH_FILE)
        }

        fn cache(&self) -> ReachCache {
            ReachCache::load(&self.cache_file())
        }

        /// The password `answer` gives for `repo` at `now`.
        fn password(&self, repo: &str, now: UnixTime, forge: &Forge) -> Option<String> {
            let request = CredentialRequest {
                protocol: Some("http".into()),
                host: Some("forge.test".into()),
                path: Some(repo.into()),
            };
            answer(&self.config, Some(&self.cache_file()), &request, now, forge).and_then(|a| {
                a.lines()
                    .find_map(|l| l.strip_prefix("password=").map(String::from))
            })
        }
    }

    /// A host daemon's configuration with no `[[github.tokens]]` and `data_dir` `dir` (#2061
    /// M5d2).
    fn config_with_data_dir(dir: &Path) -> DaemonConfig {
        std::fs::write(
            dir.join("daemon.toml"),
            format!(
                "schema = 1\n\n[daemon]\nname = \"t\"\nkind = \"kubernetes\"\ndata_dir = '{}'\n",
                dir.display()
            ),
        )
        .unwrap();
        crate::platform::config_load::load_file(&dir.join("daemon.toml"))
            .unwrap()
            .config
    }

    /// #2061 M5d2: the token a web client stored answers git for github.com only while the opt-in
    /// is on, and a config with no token of its own then has one.
    #[test]
    fn the_stored_token_answers_git_only_while_the_opt_in_is_on() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = micold_core::trackers::github_tokens::dir_in(tmp.path());
        let request = CredentialRequest {
            protocol: Some("https".into()),
            host: Some("github.com".into()),
            path: Some("acme/app".into()),
        };
        let ask = |config: &DaemonConfig| {
            let forge = Forge::new(vec![Ok(vec!["acme/app"])]);
            answer(config, None, &request, 1000, &forge)
        };

        micold_core::trackers::github_tokens::save_token(&dir, Some("github_pat_stored")).unwrap();
        let mut off = config_with_data_dir(tmp.path());
        with_stored_token(&mut off);
        assert!(off.github.tokens.is_empty(), "the opt-in is off");
        assert_eq!(ask(&off), None);

        micold_core::trackers::github_tokens::set_enabled(&dir, true).unwrap();
        let mut on = config_with_data_dir(tmp.path());
        with_stored_token(&mut on);
        assert_eq!(on.github.tokens.len(), 1);
        let reply = ask(&on).expect("the stored token answers");
        assert!(reply.contains("password=github_pat_stored"), "{reply}");

        micold_core::trackers::github_tokens::save_token(&dir, None).unwrap();
        let mut removed = config_with_data_dir(tmp.path());
        with_stored_token(&mut removed);
        assert!(removed.github.tokens.is_empty(), "no token stored");
    }

    #[test]
    fn an_entry_older_than_15_minutes_is_asked_for_again_through_answer() {
        let host = Host::new("tok\n");
        let forge = Forge::new(vec![Ok(vec!["acme/app"]), Ok(vec!["acme/app", "acme/new"])]);
        assert_eq!(
            host.password("acme/app", 1000, &forge).as_deref(),
            Some("tok")
        );
        assert_eq!(forge.left(), 1);

        host.password("acme/app", 1000 + REFRESH_SECS - 1, &forge);
        assert_eq!(forge.left(), 1, "a fresh entry is not asked for again");

        host.password("acme/app", 1000 + REFRESH_SECS, &forge);
        assert_eq!(forge.left(), 0, "a stale entry is refreshed");
        let entry = host.cache().entries.remove(0);
        assert_eq!(entry.repos, ["acme/app", "acme/new"]);
        assert_eq!(entry.fetched_at, 1000 + REFRESH_SECS);
    }

    #[test]
    fn a_failed_request_keeps_the_last_answer_and_counts_as_an_attempt() {
        let host = Host::new("tok\n");
        let forge = Forge::new(vec![Ok(vec!["acme/app"]), Err("offline".into())]);
        host.password("acme/app", 1000, &forge);
        let later = 1000 + REFRESH_SECS;
        assert_eq!(
            host.password("acme/app", later, &forge).as_deref(),
            Some("tok"),
            "offline, the cached reach still serves the token"
        );
        let entry = host.cache().entries.remove(0);
        assert_eq!(entry.repos, ["acme/app"]);
        assert_eq!(entry.fetched_at, 1000, "a failure is not a refresh");
        assert_eq!(entry.last_miss_fetch_at, later, "but it is an attempt");
    }

    #[test]
    fn a_replaced_unfiltered_token_gets_its_own_entry_and_the_old_one_is_pruned() {
        let host = Host::new("tok-1\n");
        let forge = Forge::new(vec![Ok(vec!["acme/app"]), Ok(vec!["acme/other"])]);
        host.password("acme/app", 1000, &forge);
        let old = fingerprint("tok-1");
        assert_eq!(host.cache().entries[0].fingerprint, old);

        host.replace_token("tok-2\n");
        assert_eq!(
            host.password("acme/other", 1001, &forge).as_deref(),
            Some("tok-2")
        );
        let entries = host.cache().entries;
        assert_eq!(entries.len(), 1, "the replaced token's entry is pruned");
        assert_eq!(entries[0].fingerprint, fingerprint("tok-2"));
        assert_eq!(entries[0].repos, ["acme/other"]);
    }
}

#[cfg(test)]
mod egress_tests;
