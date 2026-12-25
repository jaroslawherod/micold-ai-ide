//! `ClientMsg::RepoClone` (feature 686, FR-007): make sure a clone of a remote is in place on the
//! daemon's volume, atomically. A new clone is made in `.partial-<name>-<rand>` beside its
//! destination and renamed on success, so a failure leaves nothing half-cloned; an existing one is
//! fetched. Two requests for one destination are serialised, so the second finds the first's clone
//! and fetches (FR-023). Everything here is **blocking**: call it from `spawn_blocking`.

use std::collections::HashMap;
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex, OnceLock};

pub use micold_core::platform::cancel::CancelToken;
use micold_core::platform::protocol::messages::CloneFailureWire;

/// The retired environment variable that named the directory every clone must lie under (read only
/// with `test-env`, #1537).
pub const ROOT_ENV: &str = "MICOLD_REPOS_ROOT";

/// The configuration key that names that directory.
pub const ROOT_KEY: &str = "storage.clone_root";

/// The configured clone root: `storage.clone_root` of the configuration file, else the variable.
pub fn configured_root() -> Option<PathBuf> {
    crate::platform::settings::current().clone_root.clone()
}

fn lock_for(dest: &Path) -> Arc<Mutex<()>> {
    static LOCKS: OnceLock<Mutex<HashMap<PathBuf, Arc<Mutex<()>>>>> = OnceLock::new();
    let mut all = LOCKS
        .get_or_init(Mutex::default)
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    Arc::clone(all.entry(dest.to_path_buf()).or_default())
}

fn refuse(text: impl Into<String>) -> CloneFailureWire {
    CloneFailureWire::Other(text.into())
}

/// `dest` as a path strictly inside `root`, with no `..` in it.
fn checked_dest(root: Option<&Path>, dest: &str) -> Result<PathBuf, CloneFailureWire> {
    let Some(root) = root else {
        return Err(refuse(format!(
            "this daemon keeps no clones: `{ROOT_KEY}` is not set"
        )));
    };
    let dest = PathBuf::from(dest);
    let plain = dest.components().all(|c| {
        matches!(
            c,
            Component::RootDir | Component::Normal(_) | Component::Prefix(_)
        )
    });
    if !dest.is_absolute() || !plain || dest == root || !dest.starts_with(root) {
        return Err(refuse(format!(
            "{} is outside {}",
            dest.display(),
            root.display()
        )));
    }
    Ok(dest)
}

fn git(dir: Option<&Path>, args: &[&str]) -> Result<(), CloneFailureWire> {
    run_git(dir, args, &[], None, false)
}

/// `git` with `config` as leading `-c` pairs, killed when `cancel` fires (research R4). A
/// cancelled run is `Other("cancelled")`.
pub fn run_git(
    dir: Option<&Path>,
    args: &[&str],
    config: &[String],
    cancel: Option<&CancelToken>,
    isolated: bool,
) -> Result<(), CloneFailureWire> {
    run_git_env(dir, args, config, &[], cancel, isolated)
}

/// [`run_git`] with `env` set on the one git child: how a clone's task variables reach its
/// helper without touching the daemon's own environment (#2126 M5b).
pub fn run_git_env(
    dir: Option<&Path>,
    args: &[&str],
    config: &[String],
    env: &[(String, String)],
    cancel: Option<&CancelToken>,
    isolated: bool,
) -> Result<(), CloneFailureWire> {
    let mut cmd = Command::new("git");
    cmd.envs(env.iter().map(|(k, v)| (k, v)));
    for pair in config {
        cmd.arg("-c").arg(pair);
    }
    if let Some(dir) = dir {
        cmd.arg("-C").arg(dir);
    }
    micold_core::platform::process::no_window(&mut cmd)
        .args(args)
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("LC_ALL", "C")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    if std::env::var_os("GIT_SSH_COMMAND").is_none() {
        cmd.env("GIT_SSH_COMMAND", "ssh -o BatchMode=yes");
    }
    if isolated {
        // No system or user config: a `url.insteadOf` there cannot redirect the clone.
        cmd.env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", NULL_DEVICE);
    }
    let mut child = micold_core::access::socket_peers::spawn(&mut cmd)
        .map_err(|e| refuse(format!("could not run git: {e}")))?;
    let mut stderr = child.stderr.take();
    let reader = std::thread::spawn(move || {
        let mut text = String::new();
        if let Some(err) = stderr.as_mut() {
            let _ = std::io::Read::read_to_string(err, &mut text);
        }
        text
    });
    let status = loop {
        if cancel.is_some_and(CancelToken::is_cancelled) {
            let _ = child.kill();
            let _ = child.wait();
            let _ = reader.join();
            return Err(refuse(CANCELLED));
        }
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => std::thread::sleep(std::time::Duration::from_millis(50)),
            Err(e) => return Err(refuse(format!("could not wait for git: {e}"))),
        }
    };
    let text = reader.join().unwrap_or_default();
    if status.success() {
        Ok(())
    } else {
        Err(CloneFailureWire::classify(&text))
    }
}

#[cfg(windows)]
const NULL_DEVICE: &str = "NUL";
#[cfg(not(windows))]
const NULL_DEVICE: &str = "/dev/null";

/// The failure text of a cancelled [`run_git`].
pub const CANCELLED: &str = "cancelled";

/// The `-c` pairs that make the GitHub token stored in `token_file` the only credential helper for
/// one command (#2061 M5d2): a shell helper that reads the file when git asks, so the token is
/// in no argument and no log.
pub fn stored_token_credential_config(token_file: &Path) -> Vec<String> {
    let file = token_file.display().to_string().replace('\'', "'\\''");
    vec![
        "credential.helper=".to_owned(),
        format!(
            "credential.helper=!f() {{ test \"$1\" = get && printf 'username=x-access-token\\npassword=%s\\n' \"$(cat '{file}')\"; }}; f"
        ),
    ]
}

/// The `-c` pairs that make `gh` the only credential helper for one command (FR-012): the empty
/// value clears any configured helper, so the global git config is neither read for credentials
/// nor written. No `gh` gives no pairs: an anonymous clone.
pub fn gh_credential_config(gh: Option<&Path>) -> Vec<String> {
    match gh {
        Some(gh) => vec![
            "credential.helper=".to_owned(),
            format!(
                "credential.helper=!'{}' auth git-credential",
                gh.display().to_string().replace('\'', "'\\''")
            ),
        ],
        None => Vec::new(),
    }
}

/// Where one clone's credential comes from (FR-004, FR-011, #2126 M5b).
pub enum CloneAuth<'a> {
    /// `gh`'s login, or none: an anonymous clone.
    Gh(Option<&'a Path>),
    /// The token stored in this file (the per-daemon token, retired by M6).
    TokenFile(&'a Path),
    /// A task's socket: `-c` pairs and environment for the one git child, built by
    /// [`crate::access::credential_config::task_git_child`]. Never another source.
    Task {
        /// The leading `-c` pairs.
        config: Vec<String>,
        /// The task variables of the helper.
        env: Vec<(String, String)>,
    },
}

/// Clone `repo` from `base` (`https://github.com` outside tests) into `<root>/<owner>/<repo>`,
/// authenticated by the stored token when `token_file` is given, else by `gh` when given (FR-004,
/// FR-012). Atomic like [`ensure_clone`]; a cancel kills
/// git and removes the partial directory.
pub fn ensure_clone_github(
    root: &Path,
    base: &str,
    repo: &micold_core::trackers::github_url::RepoIdentity,
    gh: Option<&Path>,
    token_file: Option<&Path>,
    cancel: &CancelToken,
) -> Result<PathBuf, CloneFailureWire> {
    // The token a web client stored wins over `gh`'s login: a cluster daemon has none.
    let auth = match token_file {
        Some(file) => CloneAuth::TokenFile(file),
        None => CloneAuth::Gh(gh),
    };
    ensure_clone_with(root, base, repo, &auth, cancel)
}

/// [`ensure_clone_github`] with the credential source chosen by `auth`.
pub fn ensure_clone_with(
    root: &Path,
    base: &str,
    repo: &micold_core::trackers::github_url::RepoIdentity,
    auth: &CloneAuth<'_>,
    cancel: &CancelToken,
) -> Result<PathBuf, CloneFailureWire> {
    let dest = root.join(repo.owner()).join(repo.repo());
    let url = github_clone_url(base, repo);
    let lock = lock_for(&dest);
    let _held = lock.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if dest.join(".git").exists() {
        return Ok(dest);
    }
    // What a failed attempt left that is not a clone is the daemon's own: cleared before a retry.
    if dest.exists() {
        std::fs::remove_dir_all(&dest)
            .map_err(|e| refuse(format!("could not clear {}: {e}", dest.display())))?;
    }
    let partial = partial_beside(&dest)?;
    let (config, env) = match auth {
        CloneAuth::TokenFile(file) => (stored_token_credential_config(file), Vec::new()),
        CloneAuth::Gh(gh) => (gh_credential_config(*gh), Vec::new()),
        CloneAuth::Task { config, env } => (config.clone(), env.clone()),
    };
    let cloned = run_git_env(
        None,
        &["clone", "--", &url, &partial.to_string_lossy()],
        &config,
        &env,
        Some(cancel),
        true,
    )
    .and_then(|()| {
        // A clone from a test seam answers to GitHub like a real one, so its identity holds.
        let origin = github_clone_url("https://github.com", repo);
        run_git(
            Some(&partial),
            &["remote", "set-url", "origin", &origin],
            &[],
            Some(cancel),
            true,
        )
    });
    settle(cloned, &partial, &dest).map(|()| dest)
}

/// The URL git clones `repo` from: `<base>/<owner>/<repo>.git`.
pub fn github_clone_url(
    base: &str,
    repo: &micold_core::trackers::github_url::RepoIdentity,
) -> String {
    format!(
        "{}/{}/{}.git",
        base.trim_end_matches('/'),
        repo.owner(),
        repo.repo()
    )
}

/// A fresh `.partial-<name>-<pid>-<nonce>` path beside `dest`, its parent created.
fn partial_beside(dest: &Path) -> Result<PathBuf, CloneFailureWire> {
    let Some(parent) = dest.parent() else {
        return Err(refuse("the destination has no parent directory"));
    };
    std::fs::create_dir_all(parent)
        .map_err(|e| refuse(format!("could not create {}: {e}", parent.display())))?;
    let name = dest
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    Ok(parent.join(format!(".partial-{name}-{}-{nonce:x}", std::process::id())))
}

/// Clone `url` to `dest`, or fetch when `dest` already holds a clone. `root` is the daemon's
/// [`ROOT_KEY`]; a `dest` outside it is refused before git runs.
pub fn ensure_clone(root: Option<&Path>, url: &str, dest: &str) -> Result<(), CloneFailureWire> {
    let dest = checked_dest(root, dest)?;
    let lock = lock_for(&dest);
    let _held = lock.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if dest.exists() {
        if !dest.join(".git").exists() {
            return Err(refuse(format!(
                "{} exists but is not a git repository",
                dest.display()
            )));
        }
        return git(Some(&dest), &["fetch", "--all", "--prune"]);
    }
    let partial = partial_beside(&dest)?;
    let cloned = git(None, &["clone", "--", url, &partial.to_string_lossy()]);
    settle(cloned, &partial, &dest)
}

/// A failure in words, for the daemon's log.
pub fn describe(failure: &CloneFailureWire) -> String {
    match failure {
        CloneFailureWire::AuthRequired => "the remote needs a credential".into(),
        CloneFailureWire::DiskFull => "the volume is full".into(),
        CloneFailureWire::Unreachable => "the remote could not be reached".into(),
        CloneFailureWire::Other(message) => message.clone(),
    }
}

/// Makes sure the configured project is on disk: a present `path` is left as it is, an absent one
/// with a `remote` is cloned there under `root` ([`ensure_clone`]), and an absent one with no remote
/// is an error, since there is nothing to make it from (#1534, FR-014).
pub fn ensure_project(
    root: Option<&Path>,
    project: &crate::platform::settings::ConfiguredProject,
) -> Result<(), CloneFailureWire> {
    if project.path.exists() {
        return Ok(());
    }
    match &project.remote {
        Some(remote) => ensure_clone(root, remote, &project.path.to_string_lossy()),
        None => Err(refuse(format!(
            "{} is absent and has no remote to clone it from",
            project.path.display()
        ))),
    }
}

/// Move a finished clone into place, or remove the partial directory: a failure leaves nothing
/// half-cloned.
fn settle(
    cloned: Result<(), CloneFailureWire>,
    partial: &Path,
    dest: &Path,
) -> Result<(), CloneFailureWire> {
    let outcome = cloned.and_then(|()| {
        std::fs::rename(partial, dest)
            .map_err(|e| refuse(format!("could not move the clone into place: {e}")))
    });
    if outcome.is_err() {
        let _ = std::fs::remove_dir_all(partial);
    }
    outcome
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(dir: &Path, args: &[&str]) {
        let ok = Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(["-c", "user.name=t", "-c", "user.email=t@t"])
            .args(args)
            .status()
            .unwrap()
            .success();
        assert!(ok, "git {args:?}");
    }

    /// A local bare repository with one commit; returns its path.
    fn bare(base: &Path) -> PathBuf {
        let work = base.join("work");
        std::fs::create_dir_all(&work).unwrap();
        run(&work, &["init", "-q", "-b", "main"]);
        std::fs::write(work.join("a.txt"), "a").unwrap();
        run(&work, &["add", "."]);
        run(&work, &["commit", "-q", "-m", "one"]);
        let bare = base.join("remote.git");
        let ok = Command::new("git")
            .args(["clone", "-q", "--bare"])
            .arg(&work)
            .arg(&bare)
            .status()
            .unwrap()
            .success();
        assert!(ok);
        bare
    }

    fn entries(root: &Path) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(root)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }

    #[test]
    fn a_new_clone_arrives_whole_and_leaves_no_partial_directory() {
        let base = tempfile::tempdir().unwrap();
        let remote = bare(base.path());
        let root = base.path().join("repos");
        let dest = root.join("app-1");
        ensure_clone(
            Some(&root),
            &remote.to_string_lossy(),
            &dest.to_string_lossy(),
        )
        .unwrap();
        assert!(dest.join("a.txt").is_file());
        assert_eq!(entries(&root), vec!["app-1".to_string()]);
    }

    #[test]
    fn an_existing_destination_is_fetched() {
        let base = tempfile::tempdir().unwrap();
        let remote = bare(base.path());
        let root = base.path().join("repos");
        let dest = root.join("app-1");
        let (url, dest_s) = (remote.to_string_lossy(), dest.to_string_lossy());
        ensure_clone(Some(&root), &url, &dest_s).unwrap();
        // A new commit reaches the remote through a second checkout.
        let other = base.path().join("other");
        let ok = Command::new("git")
            .args(["clone", "-q"])
            .arg(&remote)
            .arg(&other)
            .status()
            .unwrap()
            .success();
        assert!(ok);
        std::fs::write(other.join("b.txt"), "b").unwrap();
        run(&other, &["add", "."]);
        run(&other, &["commit", "-q", "-m", "two"]);
        run(&other, &["push", "-q", "origin", "HEAD"]);
        ensure_clone(Some(&root), &url, &dest_s).unwrap();
        let log = Command::new("git")
            .arg("-C")
            .arg(&dest)
            .args(["log", "--oneline", "origin/main"])
            .output()
            .unwrap();
        assert_eq!(String::from_utf8_lossy(&log.stdout).lines().count(), 2);
    }

    #[test]
    fn two_requests_for_one_destination_are_serialised() {
        let base = tempfile::tempdir().unwrap();
        let remote = bare(base.path());
        let root = base.path().join("repos");
        let (url, dest) = (
            remote.to_string_lossy().into_owned(),
            root.join("app-1").to_string_lossy().into_owned(),
        );
        let results: Vec<_> = (0..2)
            .map(|_| {
                let (root, url, dest) = (root.clone(), url.clone(), dest.clone());
                std::thread::spawn(move || ensure_clone(Some(&root), &url, &dest))
            })
            .collect::<Vec<_>>()
            .into_iter()
            .map(|h| h.join().unwrap())
            .collect();
        assert_eq!(results, vec![Ok(()), Ok(())]);
        assert_eq!(entries(&root), vec!["app-1".to_string()]);
    }

    #[test]
    fn a_failed_clone_leaves_no_directory() {
        let base = tempfile::tempdir().unwrap();
        let root = base.path().join("repos");
        let missing = base.path().join("nowhere.git");
        let dest = root.join("app-1");
        let err = ensure_clone(
            Some(&root),
            &missing.to_string_lossy(),
            &dest.to_string_lossy(),
        )
        .unwrap_err();
        assert!(matches!(err, CloneFailureWire::Other(_)), "{err:?}");
        assert!(entries(&root).is_empty(), "{:?}", entries(&root));
    }

    #[test]
    fn a_destination_outside_the_root_is_refused_before_git_runs() {
        let base = tempfile::tempdir().unwrap();
        let root = base.path().join("repos");
        for dest in [
            "/etc/x",
            root.to_str().unwrap(),
            &format!("{}/../escape", root.display()),
            "relative/x",
        ] {
            let err = ensure_clone(Some(&root), "u", dest).unwrap_err();
            assert!(
                matches!(&err, CloneFailureWire::Other(t) if t.contains("is outside")),
                "{dest}: {err:?}"
            );
        }
        assert!(matches!(
            ensure_clone(None, "u", "/data/repos/x"),
            Err(CloneFailureWire::Other(t)) if t.contains("storage.clone_root")
        ));
        assert!(!root.exists());
    }

    #[test]
    fn a_failed_clone_removes_its_partial_directory_and_a_good_one_moves_into_place() {
        let base = tempfile::tempdir().unwrap();
        let (partial, dest) = (base.path().join(".partial-x"), base.path().join("x"));
        std::fs::create_dir_all(&partial).unwrap();
        std::fs::write(partial.join("f"), "f").unwrap();
        let failed = settle(Err(refuse("boom")), &partial, &dest);
        assert!(failed.is_err());
        assert!(!partial.exists() && !dest.exists());
        std::fs::create_dir_all(&partial).unwrap();
        std::fs::write(partial.join("f"), "f").unwrap();
        settle(Ok(()), &partial, &dest).unwrap();
        assert!(!partial.exists() && dest.join("f").is_file());
    }

    fn github_fixture(base: &Path) -> micold_core::trackers::github_url::RepoIdentity {
        let origin = bare(&base.join("src"));
        std::fs::create_dir_all(base.join("o")).unwrap();
        std::fs::rename(origin, base.join("o").join("r.git")).unwrap();
        micold_core::trackers::github_url::parse_github_url("https://github.com/o/r").unwrap()
    }

    #[test]
    fn a_github_clone_lands_under_owner_and_repo() {
        let tmp = tempfile::tempdir().unwrap();
        let repo = github_fixture(tmp.path());
        let root = tmp.path().join("root");
        let base = format!("file://{}", tmp.path().display());
        let dest =
            ensure_clone_github(&root, &base, &repo, None, None, &CancelToken::new()).unwrap();
        assert_eq!(dest, root.join("o").join("r"));
        assert!(dest.join("a.txt").exists());
        assert_eq!(entries(&root.join("o")), vec!["r".to_owned()]);
    }

    #[test]
    fn a_cancelled_clone_kills_git_and_leaves_no_partial() {
        let tmp = tempfile::tempdir().unwrap();
        let repo = github_fixture(tmp.path());
        let root = tmp.path().join("root");
        let base = format!("file://{}", tmp.path().display());
        let cancel = CancelToken::new();
        cancel.cancel();
        let err = ensure_clone_github(&root, &base, &repo, None, None, &cancel).unwrap_err();
        assert_eq!(err, CloneFailureWire::Other(CANCELLED.into()));
        assert!(entries(&root.join("o")).is_empty());
    }

    #[test]
    fn the_clone_command_uses_only_gh_as_its_credential_helper() {
        let repo =
            micold_core::trackers::github_url::parse_github_url("git@github.com:O/R.git").unwrap();
        assert_eq!(
            github_clone_url("https://github.com", &repo),
            format!("https://github.com/{}/{}.git", repo.owner(), repo.repo())
        );
        assert_eq!(
            gh_credential_config(Some(Path::new("/usr/bin/gh"))),
            vec![
                "credential.helper=".to_owned(),
                "credential.helper=!'/usr/bin/gh' auth git-credential".to_owned()
            ]
        );
        assert!(gh_credential_config(None).is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn the_stored_token_is_answered_to_git_from_its_file_and_is_in_no_argument() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("it's a token");
        std::fs::write(&file, "github_pat_secret\n").unwrap();
        let config = stored_token_credential_config(&file);
        assert_eq!(config[0], "credential.helper=");
        assert!(
            !config.join(" ").contains("github_pat_secret"),
            "{config:?}"
        );
        let helper = config[1].strip_prefix("credential.helper=!").unwrap();
        let out = Command::new("sh")
            .args(["-c", &format!("{helper} get")])
            .output()
            .unwrap();
        assert_eq!(
            String::from_utf8_lossy(&out.stdout),
            "username=x-access-token\npassword=github_pat_secret\n"
        );
        let out = Command::new("sh")
            .args(["-c", &format!("{helper} store")])
            .output()
            .unwrap();
        assert!(out.stdout.is_empty());
    }

    #[test]
    fn a_retry_clears_a_destination_that_is_not_a_clone() {
        let tmp = tempfile::tempdir().unwrap();
        let repo = github_fixture(tmp.path());
        let root = tmp.path().join("root");
        std::fs::create_dir_all(root.join("o/r/junk")).unwrap();
        let base = format!("file://{}", tmp.path().display());
        let dest =
            ensure_clone_github(&root, &base, &repo, None, None, &CancelToken::new()).unwrap();
        assert!(dest.join(".git").exists());
        assert!(!dest.join("junk").exists());
    }

    #[test]
    fn a_github_clone_ignores_the_user_and_system_git_config() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path().join("home");
        std::fs::create_dir_all(&home).unwrap();
        std::fs::write(
            home.join("cfg"),
            "[url \"file:///nowhere/\"]\n\tinsteadOf = file:///\n",
        )
        .unwrap();
        let out = std::process::Command::new("git")
            .env("GIT_CONFIG_GLOBAL", home.join("cfg"))
            .args(["config", "--global", "--get-regexp", "insteadof"])
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "the fixture config is read without isolation"
        );
        // With isolation the same variable is overridden: run_git sets GIT_CONFIG_GLOBAL itself.
        let isolated = run_git(
            None,
            &["config", "--global", "--get-regexp", "insteadof"],
            &[],
            None,
            true,
        );
        assert!(isolated.is_err(), "no global insteadOf is visible");
    }
}
