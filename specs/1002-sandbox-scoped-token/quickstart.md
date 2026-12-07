# Quickstart: validating #1002

## Part A — automated (no GitHub, no container runtime)

| What | Command | Expect |
|---|---|---|
| Core: PAT checks, stored file, schedule (`AtExpiry`, `refresh`, 24 h warning), git env, sanitizer, helper, migration, status texts | `mise run test-core` (cloud: `cargo test -p micold-core --all-targets`) | green |
| FR-014 container argv + FR-014 Kubernetes manifest (fake) | same, `sandbox_credentials`, `sandbox_argv`, `kube::start_tests` | no SSH key, agent socket, credential store, `GH_TOKEN` value or stored PAT path in any arg, env, mount or secret |
| FR-015 git over HTTP with the helper | `cargo test -p micold-daemon --test scoped_git_credential` | push and pull of the matching repo succeed; SSH-form remote rewritten; `git credential fill` empty for another repo or host |
| Whole gate | `mise run gate` (cloud: `scripts/gate.sh`) | green |

## Part B — real container runtime (`mise run image && mise run test-sandbox`)

The real-runtime sandbox suite starts a container daemon on a host prepared with `~/.ssh/id_ed25519`,
a running `ssh-agent`, `~/.git-credentials` and `GH_TOKEN`, with a saved profile naming
`ssh_agent` and `git_credentials`, and asserts that `docker inspect` and a `grep -r` of the
container's `/`, `$HOME` and `env` find none of them, and that `/run/micold/git` is a tmpfs.

## Part C — superseded (#1147, 2026-12-07)

Part C was a manual check with a real fine-grained PAT, against the per-daemon token and the desktop
client's settings. Both are gone: the desktop client was removed (#1959) and GitHub tokens moved to
the orchestrator, which maps one to each project and hands a session's task that token in memory
only (#2126). #1147 was closed as superseded (jaro, 2026-12-07): no new test, each step either maps
to an existing automated test of today's model or is dropped. The fake GitHub (`micold-fake-github`,
#2115, #2199) scopes nothing by repository: any `fake-good*` token opens every repository on it, so
"another repository is refused" is covered per project (a task holds only its own project's token),
not per fine-grained token.

| Step | Result | Covered by |
|---|---|---|
| 1 | DROPPED | making a real fine-grained PAT |
| 2 | DROPPED | the desktop paste form and its checks (classic `ghp_` refusal, wrong repository, no expiry, FR-009) went with the desktop client (#1959); tokens are added through the orchestrator (`add_github_token`) |
| 3 | DROPPED | real-GitHub API facts (expiry header, `permissions.push`, 404 for an unselected repository, reach listing): not modelled by the fake |
| 4 | COVERED (fake) | kind `tokens::b_flow` `each_project_clones_fetches_and_works_with_its_own_token`: each project clones and fetches with its own token, seen in the fake's log. The *Git credential for …, expires on …* status line is gone with the per-daemon token |
| 5 | COVERED (fake) | daemon `orchestrator::task_tokens_git` `a_task_pushes_a_branch_with_its_projects_token_and_a_tokenless_one_cannot` (real `git` push through the credential helper to the fake); no token in any environment or argv: `no_process_environment_or_argument_list_holds_a_token_value` and kind `tokens::b_flow` (process scan) |
| 6 | COVERED per project (fake) | daemon `task_tokens_git` `two_projects_on_one_daemon_each_use_their_own_token`, `a_project_without_a_token_fails_naming_the_project_and_sends_nothing` |
| 7 | DROPPED | no token file in the container any more (memory-only behind a task socket, #2126 M5b; `a_finished_task_leaves_no_readable_copy`); the `/hooks` 403 is a real-GitHub fact |
| 8 | COVERED (fake), reworded | daemon `task_tokens_git` `an_update_and_a_revoke_take_effect_on_the_next_git_command`; kind `tokens::relay` (a removed credential is refused by name, FR-010). The old *No git credential* line is gone |
| 9 | DROPPED | the *SSH agent* removal notice: `micold-core` `daemons.rs` keeps the text, but the web client shows it nowhere |
| 10 | DROPPED | token expiry: neither the fake nor the product reads one |
| 11 | COVERED | steps 4, 6 and 8 run on the kind cluster (`scripts/e2e-kind.sh`, CI job `kube-e2e`) |
| 12 | DROPPED | the paste form's help text went with the form (#1959) |

**Retired (#1530, 2026-11-05):** the grant/revoke wire messages (`ClientMsg::GitCredentialGrant`,
`ClientMsg::GitCredentialRevoke`) and the daemon's `sandbox_real_scoped_token` real-runtime test
that drove them no longer exist — a sandboxed daemon's git credential now comes from its
configuration file (`micold-daemon git-credential get`, `crates/micold-daemon/src/credential_config.rs`),
covered by `crates/micold-daemon/tests/git_credential_config.rs` and
`sandbox_real_no_user_credentials.rs`. The Part C table above (#1147) replaces the rows that named them.
