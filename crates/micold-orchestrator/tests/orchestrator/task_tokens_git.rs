//! #2126 M5b T042-T044 (US2, FR-008 to FR-011, SC-002 to SC-004): two projects with two tokens on
//! one daemon, each task's real `git` asking its own socket through the real credential helper
//! against the e2e suite's fake GitHub serving private repositories. The fake's log says which
//! token each git request carried.
// unix-only: sockets, `git` and `/proc`.
#![cfg(unix)]

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use micold_core::access::scoped_credential::SecretToken;
use micold_core::coordination::work_order::{HandedToken, TaskId};
use micold_daemon::access::credential_config::task_env;
use micold_daemon::access::task_tokens::TaskTokens;
use micold_e2e::trackers::fake_github::{seed_repo, start, Running};

const P1: &str = "fake-good-token-of-project-one";
const P2: &str = "fake-good-token-of-project-two";
const P1_NEW: &str = "fake-good-replacement-for-one";

struct Stand {
    _dir: tempfile::TempDir,
    forge: Running,
    tokens: TaskTokens,
    home: PathBuf,
}

fn stand() -> Stand {
    let dir = tempfile::tempdir().unwrap();
    let repos = dir.path().join("repos");
    seed_repo(&repos, "acme/app");
    seed_repo(&repos, "other/lib");
    let home = dir.path().join("home");
    std::fs::create_dir_all(&home).unwrap();
    Stand {
        forge: start(&repos, true),
        tokens: TaskTokens::new(dir.path().join("tasks")),
        home,
        _dir: dir,
    }
}

impl Stand {
    fn hold(&self, task: &str, project: &str, token: Option<(&str, &str)>) -> TaskId {
        let id = TaskId::new(task);
        let handed = token.map(|(name, value)| HandedToken::new(name, SecretToken::new(value)));
        let env = self.tokens.hold(&id, project, handed.as_ref()).unwrap();
        // The gits below are the task's own, started by this process (#2816, FR-003).
        micold_core::access::socket_peers::register(std::process::id(), &env.sock);
        id
    }

    /// `git ls-remote` of `repo` as the work of `task` runs it: its own socket, no other credential.
    fn ls_remote(&self, task: &TaskId, repo: &str) -> Output {
        let env = self.tokens.env_of(task).expect("a holding");
        Command::new("git")
            .args(["ls-remote", &format!("{}/{repo}.git", self.forge.base)])
            .envs(task_env(
                &self.forge.base,
                Path::new(env!("CARGO_BIN_EXE_micold-daemon")),
                &env,
                false,
                None,
            ))
            .env("HOME", &self.home)
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .output()
            .unwrap()
    }

    /// The tokens the fake saw on git requests, oldest first.
    fn tokens_seen(&self) -> Vec<String> {
        use base64::Engine;
        self.forge
            .requests()
            .iter()
            .filter_map(|r| r.authorization.strip_prefix("Basic "))
            .filter_map(|b| {
                base64::engine::general_purpose::STANDARD
                    .decode(b.trim())
                    .ok()
            })
            .filter_map(|b| String::from_utf8(b).ok())
            .filter_map(|c| c.split_once(':').map(|(_, t)| t.to_owned()))
            .collect()
    }
}

fn stderr(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

/// SC-002: every answer uses the token of the project in hand and none another's.
#[test]
fn two_projects_on_one_daemon_each_use_their_own_token() {
    let s = stand();
    let one = s.hold("t1", "remote:github.com/acme/app", Some(("one", P1)));
    let two = s.hold("t2", "remote:github.com/other/lib", Some(("two", P2)));
    assert!(s.ls_remote(&one, "acme/app").status.success());
    let first = s.tokens_seen();
    assert!(
        !first.is_empty() && first.iter().all(|t| t == P1),
        "{first:?}"
    );
    assert!(s.ls_remote(&two, "other/lib").status.success());
    let all = s.tokens_seen();
    assert!(all.len() > first.len());
    assert!(all[first.len()..].iter().all(|t| t == P2), "{all:?}");
}

impl Stand {
    /// A clone of `repo` made as the work of `task` runs git, with one new commit in it.
    fn clone_and_commit(&self, task: &TaskId, repo: &str) -> PathBuf {
        let env = self.tokens.env_of(task).expect("a holding");
        let work = self.home.join(repo.replace('/', "-"));
        let git = |dir: &Path, args: &[&str]| {
            let out = Command::new("git")
                .current_dir(dir)
                .args(["-c", "user.name=t", "-c", "user.email=t@example.invalid"])
                .args(args)
                .envs(task_env(
                    &self.forge.base,
                    Path::new(env!("CARGO_BIN_EXE_micold-daemon")),
                    &env,
                    false,
                    None,
                ))
                .env("HOME", &self.home)
                .env("GIT_CONFIG_GLOBAL", "/dev/null")
                .env("GIT_CONFIG_NOSYSTEM", "1")
                .output()
                .unwrap();
            assert!(out.status.success(), "git {args:?}: {}", stderr(&out));
        };
        git(
            &self.home,
            &[
                "clone",
                "-q",
                &format!("{}/{repo}.git", self.forge.base),
                work.to_str().unwrap(),
            ],
        );
        std::fs::write(work.join("pushed.txt"), "from a session\n").unwrap();
        git(&work, &["add", "pushed.txt"]);
        git(&work, &["commit", "-q", "-m", "a session's change"]);
        work
    }

    /// `git push origin HEAD:<branch>` in `work` as the work of `task` runs it.
    fn push(&self, task: &TaskId, work: &Path, branch: &str) -> Output {
        let env = self.tokens.env_of(task).expect("a holding");
        Command::new("git")
            .current_dir(work)
            .args(["push", "origin", &format!("HEAD:refs/heads/{branch}")])
            .envs(task_env(
                &self.forge.base,
                Path::new(env!("CARGO_BIN_EXE_micold-daemon")),
                &env,
                false,
                None,
            ))
            .env("HOME", &self.home)
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .output()
            .unwrap()
    }
}

/// #2199: a session's git pushes with the project's token through the task's socket; the fake
/// records the ref, the commit and the token, and a project with no token cannot push.
#[test]
fn a_task_pushes_a_branch_with_its_projects_token_and_a_tokenless_one_cannot() {
    let s = stand();
    let one = s.hold("t1", "remote:github.com/acme/app", Some(("one", P1)));
    let work = s.clone_and_commit(&one, "acme/app");
    let pushed = s.push(&one, &work, "session-work");
    assert!(pushed.status.success(), "{}", stderr(&pushed));
    let head = Command::new("git")
        .current_dir(&work)
        .args(["rev-parse", "HEAD"])
        .output()
        .unwrap();
    let head = String::from_utf8(head.stdout).unwrap();
    assert_eq!(
        s.forge.pushes(),
        [(
            "acme/app".to_owned(),
            "refs/heads/session-work".to_owned(),
            head.trim().to_owned(),
            P1.to_owned()
        )]
    );
    let none = s.hold("t3", "remote:github.com/acme/app", None);
    let refused = s.push(&none, &work, "no-token");
    assert!(!refused.status.success());
    assert_eq!(s.forge.pushes().len(), 1, "nothing more was recorded");
}

/// US2 scenario 3: a project with no token gets none, and git says which project lacks one.
#[test]
fn a_project_without_a_token_fails_naming_the_project_and_sends_nothing() {
    let s = stand();
    let three = s.hold("t3", "remote:github.com/acme/app", None);
    let out = s.ls_remote(&three, "acme/app");
    assert!(!out.status.success());
    assert!(
        stderr(&out).contains("remote:github.com/acme/app"),
        "{}",
        stderr(&out)
    );
    assert!(s.tokens_seen().is_empty());
}

/// FR-010: an update is used by the very next git command; a revoke fails it, naming the token.
#[test]
fn an_update_and_a_revoke_take_effect_on_the_next_git_command() {
    let s = stand();
    let one = s.hold("t1", "remote:github.com/acme/app", Some(("one", P1)));
    assert!(s.ls_remote(&one, "acme/app").status.success());
    let before = s.tokens_seen().len();
    s.tokens
        .update("one", &SecretToken::new(P1_NEW), std::slice::from_ref(&one));
    assert!(s.ls_remote(&one, "acme/app").status.success());
    let after = s.tokens_seen();
    assert!(after.len() > before);
    assert!(after[before..].iter().all(|t| t == P1_NEW), "{after:?}");
    s.tokens.revoke("one", std::slice::from_ref(&one));
    let out = s.ls_remote(&one, "acme/app");
    assert!(!out.status.success());
    assert!(stderr(&out).contains("token one"), "{}", stderr(&out));
    assert!(
        !stderr(&out).contains(P1_NEW) && !stderr(&out).contains(P1),
        "no value in the message"
    );
}

/// FR-009 and SC-004: when the work ends the token is gone: no socket, nothing readable.
#[test]
fn a_finished_task_leaves_no_readable_copy() {
    let s = stand();
    let one = s.hold("t1", "remote:github.com/acme/app", Some(("one", P1)));
    let env = s.tokens.env_of(&one).unwrap();
    assert!(s.ls_remote(&one, "acme/app").status.success());
    s.tokens.end(&one);
    assert!(!env.sock.exists());
    assert!(micold_daemon::access::task_tokens::ask(&env.sock).is_err());
}

/// SC-003 (T044): no process's `environ` or `cmdline` holds a value while a session's shell and
/// git run for the task: the helper reads the socket, the environment carries only names.
#[test]
fn no_process_environment_or_argument_list_holds_a_token_value() {
    let s = stand();
    let one = s.hold("t1", "remote:github.com/acme/app", Some(("one", P1)));
    let env = s.tokens.env_of(&one).unwrap();
    // A stand-in for the session's shell, alive while the scan runs.
    let mut shell = Command::new("sleep")
        .arg("30")
        .envs(task_env(
            &s.forge.base,
            Path::new(env!("CARGO_BIN_EXE_micold-daemon")),
            &env,
            false,
            None,
        ))
        .spawn()
        .unwrap();
    assert!(s.ls_remote(&one, "acme/app").status.success());
    let mut readable = 0;
    let mut found = Vec::new();
    for entry in std::fs::read_dir("/proc").unwrap().flatten() {
        for file in ["environ", "cmdline"] {
            if let Ok(bytes) = std::fs::read(entry.path().join(file)) {
                readable += 1;
                if String::from_utf8_lossy(&bytes).contains(P1) {
                    found.push(entry.path().join(file));
                }
            }
        }
    }
    let _ = shell.kill();
    let _ = shell.wait();
    assert!(readable > 0, "the scan reached some process");
    assert!(found.is_empty(), "a token value in {found:?}");
}
