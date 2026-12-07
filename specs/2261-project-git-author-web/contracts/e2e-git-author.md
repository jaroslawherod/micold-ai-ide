# Contract: kind e2e `tokens::git_author` (#2261, FR-008)

File `crates/micold-e2e/tests/tokens/git_author.rs`; `cluster_or_skip("tokens::git_author")`.

1. `cloned_project(api, ws, "daemon-0", "https://github.com/octo/repo")`; its default location
   (`<project>#`, as `b_flow.rs`). Precondition: `in_daemon(cluster, "git config --get user.name; git config --get user.email")` prints nothing.
2. `update_project` with `git_identity {name: "Ada Lovelace", email: "ada@example.org"}`; assert the reply's
   project lists it.
3. `create_session` `kind: "terminal"`, `open_terminal`, `terminal_input` of one line that commits
   `--allow-empty` and writes `git log -1 --format='%an|%ae|%cn|%ce'` to `/tmp/git-author-1`. Poll
   `in_daemon("cat /tmp/git-author-1")`; assert `Ada Lovelace|ada@example.org|Ada Lovelace|ada@example.org`.
4. `update_project` with `git_identity: null`; `end_session`; new terminal session; its line records
   `git commit` exit status, `[ -n "$MICOLD_GIT_IDENTITY_MISSING" ]` and the HEAD author name to
   `/tmp/git-author-2`. Assert non-zero status, missing is set, HEAD author is still `Ada Lovelace` from step 3's commit (the refused commit
   created nothing).
5. Drop guard: `git_identity: null` and `end_session` for any session left.
