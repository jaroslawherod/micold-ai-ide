//! T034 (#2816, FR-002; contracts/link-and-socket.md, *Task socket*): what a task's socket answers
//! to a request with and without a repository.

use micold_core::access::scoped_credential::SecretToken;
use micold_core::coordination::work_order::{HandedToken, RepositoryGrant, TaskId};
use micold_daemon::access::task_tokens::{ask, ask_for, HeldRow, TaskEnv, TaskTokens};

const ONE: &str = "ghp_token_of_repository_one";
const TWO: &str = "ghp_token_of_repository_two";

fn handed(name: &str, value: &str) -> HandedToken {
    HandedToken::new(name, SecretToken::new(value))
}

fn grant(repository: &str, token: Option<HandedToken>) -> RepositoryGrant {
    RepositoryGrant {
        repository: repository.to_owned(),
        token,
    }
}

fn tokens() -> (tempfile::TempDir, TaskTokens) {
    let dir = tempfile::tempdir().unwrap();
    let tokens = TaskTokens::new(dir.path().join("tasks"));
    (dir, tokens)
}

/// A workspace over two repositories, held; this process asks as its session would.
fn workspace(tokens: &TaskTokens, forge: &str) -> TaskEnv {
    let env = tokens
        .hold_repositories(
            &TaskId::new("w1"),
            "app",
            &[
                grant("github.com/octo/one", Some(handed("a", ONE))),
                grant("github.com/octo/two", Some(handed("b", TWO))),
            ],
            forge,
        )
        .unwrap();
    micold_core::access::socket_peers::register(std::process::id(), &env.sock);
    env
}

fn got(env: &TaskEnv, repository: &str) -> Result<String, String> {
    ask_for(&env.sock, Some(repository)).map(|t| t.expose().to_owned())
}

#[test]
fn a_task_with_one_grant_answers_a_request_with_and_without_a_repository() {
    let (_dir, tokens) = tokens();
    let env = tokens
        .hold(&TaskId::new("t1"), "app", Some(&handed("a", ONE)))
        .unwrap();
    micold_core::access::socket_peers::register(std::process::id(), &env.sock);
    assert_eq!(ask(&env.sock).unwrap().expose(), ONE);
    assert_eq!(got(&env, "github.com/octo/one").as_deref(), Ok(ONE));
}

#[test]
fn a_task_with_several_answers_each_repository_with_its_own_token() {
    let (_dir, tokens) = tokens();
    let env = workspace(&tokens, "github.com");
    assert_eq!(got(&env, "github.com/octo/one").as_deref(), Ok(ONE));
    assert_eq!(got(&env, "github.com/octo/two").as_deref(), Ok(TWO));
    let refused = got(&env, "github.com/octo/three").unwrap_err();
    assert!(refused.contains("github.com/octo/three"), "{refused}");
}

#[test]
fn a_bare_request_of_a_task_with_several_is_told_to_run_in_a_repositorys_directory() {
    let (_dir, tokens) = tokens();
    let env = workspace(&tokens, "github.com");
    let refused = ask(&env.sock).unwrap_err();
    assert!(refused.contains("directory"), "{refused}");
    assert!(!refused.contains("ghp_"), "{refused}");
}

#[test]
fn the_host_compares_without_case_and_a_trailing_git_is_ignored() {
    let (_dir, tokens) = tokens();
    let env = workspace(&tokens, "github.com");
    for asked in [
        "GitHub.com/octo/two",
        "github.com/octo/two.git",
        "GITHUB.COM/octo/two.git/",
    ] {
        assert_eq!(got(&env, asked).as_deref(), Ok(TWO), "{asked}");
    }
}

/// The kind stack's git reaches github.com at another address and names that one.
#[test]
fn a_request_at_the_address_of_the_forge_is_for_github_com() {
    let (_dir, tokens) = tokens();
    let env = workspace(&tokens, "fake-github");
    assert_eq!(got(&env, "fake-github:8080/octo/two").as_deref(), Ok(TWO));
    assert_eq!(got(&env, "github.com/octo/one").as_deref(), Ok(ONE));
    assert!(got(&env, "other-host/octo/one").is_err());
}

#[test]
fn a_change_of_a_token_reaches_the_repositories_that_use_it_by_its_name() {
    let (_dir, tokens) = tokens();
    let env = workspace(&tokens, "github.com");
    let task = TaskId::new("w1");
    tokens.update(
        "b",
        &SecretToken::new("ghp_new"),
        std::slice::from_ref(&task),
    );
    assert_eq!(got(&env, "github.com/octo/two").as_deref(), Ok("ghp_new"));
    assert_eq!(got(&env, "github.com/octo/one").as_deref(), Ok(ONE));
    tokens.revoke("a", std::slice::from_ref(&task));
    let refused = got(&env, "github.com/octo/one").unwrap_err();
    assert!(refused.contains("token a was removed"), "{refused}");
    assert_eq!(got(&env, "github.com/octo/two").as_deref(), Ok("ghp_new"));
}

#[test]
fn held_again_the_task_keeps_its_socket_and_a_repository_without_a_token_is_named() {
    let (_dir, tokens) = tokens();
    let env = workspace(&tokens, "github.com");
    let again = tokens
        .hold_repositories(
            &TaskId::new("w1"),
            "app",
            &[
                grant("github.com/octo/one", Some(handed("a", "ghp_later"))),
                grant("github.com/octo/two", None),
            ],
            "github.com",
        )
        .unwrap();
    assert_eq!(env, again);
    assert_eq!(got(&env, "github.com/octo/one").as_deref(), Ok("ghp_later"));
    let refused = got(&env, "github.com/octo/two").unwrap_err();
    assert!(refused.contains("github.com/octo/two"), "{refused}");
    assert_eq!(
        tokens.held(),
        [HeldRow {
            token_name: "a".to_owned(),
            project: "app".to_owned(),
            task_id: TaskId::new("w1"),
        }]
    );
}
