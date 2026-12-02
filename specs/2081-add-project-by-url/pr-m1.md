<!-- claude-projects-attribution: {"github_login":"jaroslawherod"} -->
_Requested by **jaro** · [project thread](https://claude.ai/code/project/chan_01RyHdfvmnDGyHasLedRFLeQ?thread=cmsg_01RyHdfvmnDGyHasLedRFLeQVbTCtWBdrMaih2WUtpvCWU)_

Title: #2081: Add a project by GitHub repository URL and clone it automatically

Part of #2081, milestone M1 of 2 (daemon, wire and API). The web client follows in M2.

## What changes

- `add_project` over `/api/ws` takes `url` as well as `path`. A GitHub URL (`https://` or `git@`, any case, `.git` optional) is answered `project_added` at once with the project id `d1:remote:github.com/<owner>/<repo>`. The daemon then clones it in the background to `<clone_root>/<owner>/<repo>`.
- The clone uses the daemon's own `gh` login through a per-command credential helper (`git -c credential.helper= -c credential.helper='!gh auth git-credential'`). It never touches the global git config, and it clones anonymously when no `gh` is installed.
- While a project is cloning, or after its clone failed, its row carries `clone: {state, repo[, reason]}`. In that time `create_worktree` and session creation are refused with `not_ready`. A failure is reported as a class only (`not_found_or_no_access`, `unreachable`, `disk_full`, `interrupted`, `other`); git's text goes to the daemon's log with credentials scrubbed.
- Adding the same repository again, in either URL form or from concurrent requests, gives one project. Re-adding a failed one retries the clone. Removing a project that is not ready cancels its clone and deletes its directory and any `.partial-*`. A project added by path keeps its files.
- `clones.json` sits beside `projects.json`. At startup, before the socket accepts, the daemon deletes orphaned `.partial-*` directories, marks a clone that was running as `failed(interrupted)` and drops entries for projects that are gone.
- Protocol version 89. New `ErrorKind`s: `InvalidUrl`, `NoCloneRoot`, `NotReady`. Regenerated client API types and added `addProjectByUrl` to the protocol package.
- User guide: *Adding a project by GitHub URL* in `docs/user-guide/daemon-configuration.md`.

## Tests

- `repo_clone` unit tests: a GitHub clone lands under owner/repo, a cancelled clone leaves no partial, and the built credential-helper arguments are checked.
- `project_clone` unit tests: ledger, reason classifier, scrubbing.
- `tests/orchestrator/ws_projects.rs`: add by URL end to end against a local bare repo, `invalid_url`, `bad_request`, `no_clone_root`, failed clone with `not_ready`, retry, forget deleting files, concurrent adds.
- `tests/clone_restart.rs`: restart recovery and `kill_mid_clone_leaves_no_partial`.
- `packages/protocol/tests/real/projects.test.ts`: request shape of `addProjectByUrl`.

🤖 Generated with [Claude Code](https://claude.com/claude-code)

https://claude.ai/code/session_01NCdYvLtjy9xkdvD7EeYrh2
