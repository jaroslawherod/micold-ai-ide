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

## Part C — against the fake GitHub (#1147, 2026-12-07)

Part C was a manual check with a real fine-grained PAT. It now runs against the fake GitHub of the
kind e2e stack (`micold-fake-github`, #2115, #2199), no real PAT and no network GitHub. The model it
checks is today's (#2126): the orchestrator owns the GitHub tokens, a project maps to one, and a
session's task holds that token in memory (the `Authorization` the fake sees is the proof). The fake
models a fine-grained token that selects one repository: a token named `fake-good-only-<owner>.<repo>`
opens that repository for git and no other (unit tests in `crates/micold-e2e/src/fake_github.rs`).

Run: `scripts/e2e-kind.sh` (CI job `kube-e2e`), suite `tokens`, test
`tokens::scoped::a_repository_scoped_token_works_for_its_repository_only`
(`crates/micold-e2e/tests/tokens/scoped.rs`). It skips where kind is missing.

| Step | Result | Covered by |
|---|---|---|
| 1 | DONE (fake) | the token `fake-good-only-scoped.mine`, scoped to `scoped/mine` by the fake |
| 2 | DROPPED | the desktop client's paste form and its checks (classic `ghp_` refusal, wrong repository, no expiry, FR-009) were removed with the desktop client (#1959); tokens are added in the web client and the orchestrator stores them (`add_github_token`, #2126), which the test does |
| 3 | DROPPED | real-GitHub API facts (expiry header, `permissions.push`, the 404 for an unselected repository, the reach listing): the fake does not model them and the product no longer checks them |
| 4 | DONE (fake) | `scoped.rs`: the project `scoped/mine` is cloned with the scoped token (a private repository: the clone proves the token) and a terminal session is started. The status line *Git credential for ..., expires on ...* is gone with the per-daemon token |
| 5 | DONE (fake) | `scoped.rs`: commit, `git push` and `git pull` over HTTPS succeed; the fake's `/__pushes` records the push with the scoped token. No token in the terminal's environment: `tokens::b_flow` (SC-003 scan of every process's argv and environment) |
| 6 | DONE (fake) | `scoped.rs`: `git ls-remote` of the private `scoped/other` (it exists on the fake) is refused with the scoped token (US2-2) |
| 7 | PARTLY DONE | the token file in the container is gone (the task holds the token in memory behind a socket: #2126 M5b); that only the scoped repository opens with the token is step 6. The `/hooks` 403 (SC-003) is a real-GitHub fact: DROPPED |
| 8 | DONE (fake), reworded | `scoped.rs`: after `remove_github_token` the same terminal's push fails and git prints `micold: no GitHub token for this task: the GitHub token scoped-token was removed; work for ... cannot use it`; the fake records no second push. The old *No git credential* status line and the re-paste are gone; a replaced token reaching running work is `tokens::flow` / `ws_clone_token` (#2126 FR-010) |
| 9 | DROPPED | the removal notice for a daemon saved with *SSH agent* ticked: `micold-core` `daemons.rs` still carries the text, but nothing in the web client (`apps/`, `packages/`) shows it, so no user sees it; core `daemons_migration` covers the migration |
| 10 | DROPPED | expiry warnings and the expiry of the token: the fake models no expiry and the product no longer reads one |
| 11 | COVERED | the kind cluster is the stack steps 4 to 8 run on |
| 12 | DROPPED | the paste form's help text: the form was removed (#1959) |

**Retired (#1530, 2026-11-05):** the grant/revoke wire messages (`ClientMsg::GitCredentialGrant`,
`ClientMsg::GitCredentialRevoke`) and the daemon's `sandbox_real_scoped_token` real-runtime test
that drove them no longer exist — a sandboxed daemon's git credential now comes from its
configuration file (`micold-daemon git-credential get`, `crates/micold-daemon/src/credential_config.rs`),
covered by `crates/micold-daemon/tests/git_credential_config.rs` and
`sandbox_real_no_user_credentials.rs`. The Part C table above (#1147) replaces the rows that named them.
